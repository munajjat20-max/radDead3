//! Touch controls for phones. Fingers go through `zs_core::Touchpad`, which decides what each one
//! means; this turns the answer into the key, mouse and look input the desktop already uses (so
//! no other system has to know about touch) and draws the on-screen buttons.

use std::collections::HashSet;
use std::hash::Hash;

use bevy::input::InputSystem;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use zs_core::{TouchButton, TouchLayout, Touchpad, Vec2 as Flat, WEAPON_SLOTS};

use crate::player_health::PlayerHealthRes;
use crate::settings::{Screen, Settings};
use crate::vehicles::Driving;

/// One pixel of finger drag turns the view like this many pixels of mouse movement, so the look
/// code (zoom scaling, sight steering) needs no touch case: 3 is about 0.0066 radians a pixel,
/// half a turn for a drag across half a phone screen. The two buttons at the top change it.
const START_LOOK_SCALE: f32 = 3.0;
/// Each press of a sensitivity button multiplies or divides by this, within the limits.
const LOOK_STEP: f32 = 1.25;
const LOOK_RANGE: (f32, f32) = (0.8, 12.0);

/// Keys for weapon slots 0 to 8: guns 1 to 8, then 0 for empty hands.
const SLOT_KEYS: [KeyCode; WEAPON_SLOTS as usize] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit0,
];

/// The fingers and what they are doing.
#[derive(Resource)]
struct TouchRes(Touchpad);

/// How much a pixel of finger drag counts for, see `START_LOOK_SCALE`.
#[derive(Resource)]
pub struct LookScale(pub f32);

/// Where the move stick says to walk this frame: `x` right, `y` forward, at most 1 long.
/// `drive_player` adds it to the keys, so the stick is analog.
#[derive(Resource, Default)]
pub struct TouchWalk(pub Flat);

/// Whether the on-screen controls show: always on Android, on other systems after the first touch.
#[derive(Resource)]
pub struct TouchShown(pub bool);

/// The keys and mouse buttons the touch controls are holding down, so only those are let go.
#[derive(Resource, Default)]
struct Injected {
    keys: HashSet<KeyCode>,
    mouse: HashSet<MouseButton>,
}

/// One drawn control.
#[derive(Component, Clone, Copy)]
enum View {
    Pad(TouchButton),
    StickBase,
    StickKnob,
}

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TouchRes(Touchpad::new(1280.0, 720.0)))
            .insert_resource(TouchShown(cfg!(target_os = "android")))
            .insert_resource(LookScale(START_LOOK_SCALE))
            .init_resource::<TouchWalk>()
            .init_resource::<Injected>()
            .add_systems(Startup, spawn_controls)
            // After Bevy has gathered this frame's keys and mouse, so what is added here is seen
            // by every system in `Update` and cleared again before the next frame.
            // The mouse speed setting scales the real mouse only, so it comes before touch adds its look.
            .add_systems(
                PreUpdate,
                (scale_mouse, read_touch).chain().after(InputSystem),
            )
            .add_systems(
                Update,
                (
                    apply_touch_settings,
                    edit_layout.run_if(crate::settings::editing),
                    draw_controls,
                )
                    .chain(),
            );
    }
}

/// Presses and releases `held` so `input` matches `want`.
fn sync<T: Copy + Eq + Hash + Send + Sync + 'static>(
    input: &mut ButtonInput<T>,
    held: &mut HashSet<T>,
    want: HashSet<T>,
) {
    for button in want.difference(held) {
        input.press(*button);
    }
    for button in held.difference(&want) {
        input.release(*button);
    }
    *held = want;
}

/// The mouse sensitivity setting.
fn scale_mouse(settings: Res<Settings>, mut motion: ResMut<AccumulatedMouseMotion>) {
    motion.delta *= settings.mouse;
}

/// Hands the player's button size and positions to the touch pad.
fn apply_touch_settings(settings: Res<Settings>, mut pad: ResMut<TouchRes>) {
    if settings.is_changed() {
        pad.0.set_tweaks(&settings.touch_layout);
    }
}

/// While editing the layout, a finger (or the mouse) that lands on a button drags it.
fn edit_layout(
    touches: Res<Touches>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    pad: Res<TouchRes>,
    mut settings: ResMut<Settings>,
    mut grabbed: Local<Option<(TouchButton, Flat)>>,
    mut was_down: Local<bool>,
) {
    let pointer = touches
        .iter()
        .next()
        .map(|touch| touch.position())
        .or_else(|| {
            window
                .cursor_position()
                .filter(|_| mouse.pressed(MouseButton::Left))
        })
        .map(|at| Flat::new(at.x, at.y));
    let Some(at) = pointer else {
        *grabbed = None;
        *was_down = false;
        return;
    };
    let layout = pad.0.layout();
    if !*was_down {
        // Remember how far the finger was from the button's middle, so it does not jump.
        *grabbed = layout.button_at(at).and_then(|button| {
            let (_, shape) = layout.buttons.iter().find(|(b, _)| *b == button)?;
            Some((
                button,
                Flat::new(shape.center.x - at.x, shape.center.y - at.y),
            ))
        });
    }
    *was_down = true;
    if let Some((button, grip)) = *grabbed {
        let (width, height) = (layout.size.x, layout.size.y);
        let designed = TouchLayout::new(width, height);
        if let Some((_, home)) = designed.buttons.iter().find(|(b, _)| *b == button) {
            let offset = Flat::new(
                (at.x + grip.x - home.center.x) / width,
                (at.y + grip.y - home.center.y) / height,
            );
            settings.touch_layout.set_offset(button, offset);
        }
    }
}

/// Feeds this frame's fingers into the game's input.
fn read_touch(
    mut events: EventReader<TouchInput>,
    mut pad: ResMut<TouchRes>,
    mut injected: ResMut<Injected>,
    mut shown: ResMut<TouchShown>,
    mut walk: ResMut<TouchWalk>,
    mut look: ResMut<LookScale>,
    mut last_held: Local<HashSet<TouchButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    health: Res<PlayerHealthRes>,
    screen: Res<Screen>,
) {
    let playing = *screen == Screen::Playing;
    pad.0
        .resize(window.width().max(1.0), window.height().max(1.0));
    let mut touched = false;
    for event in events.read() {
        let at = Flat::new(event.position.x, event.position.y);
        // Taps on a menu must not press the game's hidden buttons, but lifting a finger always counts.
        match event.phase {
            TouchPhase::Started if playing => pad.0.start(event.id, at),
            TouchPhase::Moved if playing => pad.0.moved(event.id, at),
            TouchPhase::Ended | TouchPhase::Canceled => pad.0.end(event.id),
            _ => {}
        }
        touched = true;
    }
    if touched {
        shown.0 = true;
    }
    if shown.0 && playing {
        // The look, fire and aim code only listens while the cursor is captured, and a phone has
        // none to capture, so keep it marked captured. Checked every frame, not only on touch:
        // the window can drop the mark, and the locked scope would then fail until the next touch.
        // (Android answers that it cannot lock a cursor and logs an error; nothing else depends on it.)
        if window.cursor_options.grab_mode == CursorGrabMode::None {
            window.cursor_options.grab_mode = CursorGrabMode::Locked;
            window.cursor_options.visible = false;
        }
    }

    let frame = pad.0.frame();
    if !playing {
        // A menu is up: let go of everything the touch controls were holding.
        walk.0 = Flat::ZERO;
        last_held.clear();
        sync(&mut keys, &mut injected.keys, HashSet::new());
        sync(&mut mouse, &mut injected.mouse, HashSet::new());
        return;
    }
    walk.0 = frame.walk;
    motion.delta += Vec2::new(frame.look.x, frame.look.y) * look.0;

    let mut want_keys = HashSet::new();
    let mut want_mouse = HashSet::new();
    let now: HashSet<TouchButton> = frame.held.iter().copied().collect();
    for button in &frame.held {
        // The sensitivity buttons act once per press, not every frame they are down.
        let pressed = !last_held.contains(button);
        match *button {
            TouchButton::SensUp if pressed => {
                look.0 = (look.0 * LOOK_STEP).min(LOOK_RANGE.1);
            }
            TouchButton::SensDown if pressed => {
                look.0 = (look.0 / LOOK_STEP).max(LOOK_RANGE.0);
            }
            TouchButton::SensUp | TouchButton::SensDown => {}
            TouchButton::Fire | TouchButton::FireLeft => {
                want_mouse.insert(MouseButton::Left);
            }
            // The pad itself toggles aim (see `Touchpad`), so it is held for as long as it is on.
            TouchButton::Aim => {
                want_mouse.insert(MouseButton::Right);
            }
            TouchButton::Jump => {
                want_keys.insert(KeyCode::Space);
            }
            TouchButton::Crouch => {
                want_keys.insert(KeyCode::KeyC);
            }
            TouchButton::Prone => {
                want_keys.insert(KeyCode::KeyZ);
            }
            TouchButton::Reload => {
                want_keys.insert(KeyCode::KeyR);
            }
            TouchButton::Heal => {
                want_keys.insert(KeyCode::KeyH);
            }
            TouchButton::Brick => {
                want_keys.insert(KeyCode::KeyG);
            }
            TouchButton::Bottle => {
                want_keys.insert(KeyCode::KeyB);
            }
            TouchButton::Light => {
                want_keys.insert(KeyCode::KeyL);
            }
            TouchButton::Laser => {
                want_keys.insert(KeyCode::KeyK);
            }
            TouchButton::Use => {
                want_keys.insert(KeyCode::KeyE);
            }
            TouchButton::Slot(n) => {
                if let Some(key) = SLOT_KEYS.get(usize::from(n)) {
                    want_keys.insert(*key);
                }
            }
        }
    }
    // Sprinting tucks the gun away, so it is left out while the sights are up.
    if frame.sprint && !now.contains(&TouchButton::Aim) {
        want_keys.insert(KeyCode::ShiftLeft);
    }
    *last_held = now;
    // Any tap brings you back after dying.
    if frame.touched && health.0.is_dead() {
        want_keys.insert(KeyCode::Enter);
    }
    sync(&mut keys, &mut injected.keys, want_keys);
    sync(&mut mouse, &mut injected.mouse, want_mouse);
}

/// What to write on a button.
fn label(button: TouchButton) -> String {
    match button {
        TouchButton::Fire | TouchButton::FireLeft => "FIRE".into(),
        TouchButton::Aim => "AIM".into(),
        TouchButton::Jump => "JUMP".into(),
        TouchButton::Crouch => "DUCK".into(),
        TouchButton::Prone => "PRONE".into(),
        TouchButton::Reload => "R".into(),
        TouchButton::Heal => "+".into(),
        TouchButton::Brick => "G".into(),
        TouchButton::Bottle => "B".into(),
        TouchButton::Light => "LIGHT".into(),
        TouchButton::Laser => "LASER".into(),
        TouchButton::Use => "DRIVE".into(),
        TouchButton::SensDown => "-".into(),
        TouchButton::SensUp => "+".into(),
        TouchButton::Slot(n) => ((n + 1) % WEAPON_SLOTS).to_string(),
    }
}

fn button_color(button: TouchButton, alpha: f32) -> Color {
    match button {
        TouchButton::Fire | TouchButton::FireLeft => Color::srgba(0.9, 0.2, 0.15, alpha),
        _ => Color::srgba(1.0, 1.0, 1.0, alpha),
    }
}

/// Makes a node for every button, the stick's base and its knob. `draw_controls` places them.
fn spawn_controls(mut commands: Commands, pad: Res<TouchRes>) {
    let circle = |view: View| {
        (
            view,
            Node {
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderRadius::all(Val::Percent(50.0)),
            Visibility::Hidden,
        )
    };
    for (button, shape) in &pad.0.layout().buttons {
        let size = (shape.radius * 0.5).clamp(11.0, 26.0);
        commands
            .spawn(circle(View::Pad(*button)))
            .with_children(|parent| {
                parent.spawn((
                    Text::new(label(*button)),
                    TextFont {
                        font_size: size,
                        ..default()
                    },
                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
                ));
            });
    }
    commands.spawn(circle(View::StickBase));
    commands.spawn(circle(View::StickKnob));
}

/// Puts each control where `Touchpad`'s layout says and lights the ones being pressed.
fn draw_controls(
    pad: Res<TouchRes>,
    shown: Res<TouchShown>,
    screen: Res<Screen>,
    settings: Res<Settings>,
    mut views: Query<(&View, &mut Node, &mut BackgroundColor, &mut Visibility, Option<&Children>)>,
    mut texts: Query<&mut Text>,
    driving: Res<Driving>,
    loot_in_reach: Option<Res<crate::loot::LootInReach>>,
) {
    // Hidden behind the menus; always drawn while the player is arranging them.
    let on = match *screen {
        Screen::Playing => shown.0,
        Screen::EditLayout => true,
        _ => false,
    };
    let see = settings.touch_visibility;
    let layout = pad.0.layout();
    let stick = pad.0.stick();
    let riding = driving.car.is_some();
    for (view, mut node, mut color, mut visibility, children) in &mut views {
        // In a vehicle only the driving buttons show, and DRIVE shows only when there is one.
        let mut wanted_button = true;
        if let View::Pad(button) = *view {
            if *screen == Screen::Playing {
                let has_loot = loot_in_reach.as_ref().is_some_and(|r| r.0);
                wanted_button = match button {
                    TouchButton::Use => riding || driving.near.is_some() || has_loot,
                    TouchButton::Jump | TouchButton::Light | TouchButton::SensUp | TouchButton::SensDown => true,
                    _ => !riding,
                };
            }
            let has_loot = loot_in_reach.as_ref().is_some_and(|r| r.0);
            let renamed = match button {
                TouchButton::Use => Some(if riding {
                    "EXIT"
                } else if driving.near.is_some() {
                    "DRIVE"
                } else if has_loot {
                    "TAKE"
                } else {
                    "USE"
                }),
                TouchButton::Jump => Some(if riding { "BRAKE" } else { "JUMP" }),
                _ => None,
            };
            if let Some(name) = renamed {
                for &child in children.into_iter().flatten() {
                    if let Ok(mut text) = texts.get_mut(child)
                        && text.0 != name
                    {
                        text.0 = name.into();
                    }
                }
            }
        }
        let (center, radius, paint) = match *view {
            View::Pad(button) => {
                let Some((_, shape)) = layout.buttons.iter().find(|(b, _)| *b == button) else {
                    continue;
                };
                let alpha = (if pad.0.is_down(button) { 0.4 } else { 0.16 }) * see;
                (
                    Some(shape.center),
                    shape.radius,
                    button_color(button, alpha),
                )
            }
            View::StickBase => (
                stick.map(|(base, _)| base),
                layout.stick_radius,
                Color::srgba(1.0, 1.0, 1.0, 0.1 * see),
            ),
            View::StickKnob => (
                stick.map(|(_, knob)| knob),
                layout.stick_radius * 0.4,
                Color::srgba(1.0, 1.0, 1.0, 0.3 * see),
            ),
        };
        let wanted = match center {
            Some(_) if on && wanted_button => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
        visibility.set_if_neq(wanted);
        let Some(center) = center else {
            continue;
        };
        let (left, top, side) = (
            Val::Px(center.x - radius),
            Val::Px(center.y - radius),
            Val::Px(radius * 2.0),
        );
        if node.left != left || node.top != top || node.width != side {
            node.left = left;
            node.top = top;
            node.width = side;
            node.height = side;
        }
        color.set_if_neq(BackgroundColor(paint));
    }
}
