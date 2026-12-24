//! The main menu, the pause menu, the settings screen and the touch-layout editor, plus the
//! sound every button makes. One screen is up at a time (`Screen`); only `Playing` runs the game.

use bevy::audio::{AudioSinkPlayback, Volume};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

use crate::credits::{CREDITS, CreditsPage, PER_PAGE, page_count};
use crate::music::Music;
use crate::settings::{Screen, Setting, Settings, SettingsFrom};
use crate::touch::{LookScale, TouchShown};

const CLICK: &str = "audio/ui/ui_menu_click.ogg";
const CONFIRM: &str = "audio/ui/ui_menu_confirm.ogg";
const BACK: &str = "audio/ui/ui_menu_back.ogg";

/// Seconds a step button is held before it starts repeating, and the pause between repeats.
const REPEAT_DELAY: f32 = 0.4;
const REPEAT_EVERY: f32 = 0.07;

const TEXT: Color = Color::srgb(0.62, 0.62, 0.58);
const BRIGHT: Color = Color::srgb(0.92, 0.92, 0.86);
const ACCENT: Color = Color::srgb(0.95, 0.78, 0.35);
const HOVER: Color = Color::srgba(1.0, 1.0, 1.0, 0.08);
const PRESSED: Color = Color::srgba(1.0, 1.0, 1.0, 0.2);

/// Everything on the current screen; thrown away and rebuilt when the screen changes.
#[derive(Component)]
struct MenuRoot;

/// The small pause button shown while playing on a touch screen.
#[derive(Component)]
struct PauseButton;

/// A sound that belongs to the menus and plays even while the game is paused.
#[derive(Component)]
struct UiSound;

/// A number shown in the settings.
#[derive(Component)]
struct Value(Setting);

/// What a button does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Action {
    Play,
    OpenSettings,
    OpenCredits,
    /// Turns the credits page: -1 back, 1 on.
    Page(i8),
    Quit,
    Back,
    MainMenu,
    Pause,
    Step(Setting, f32),
    Toggle(Setting),
    EditLayout,
    ResetLayout,
    DoneEditing,
}

/// Tracks a held button so a step button repeats while it is held down.
#[derive(Component, Default)]
struct Hold {
    held: bool,
    next: f32,
}

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        // After the game's own systems, so the click that starts the game is not also a shot.
        app.add_systems(
            PostUpdate,
            (hotkeys, handle_buttons, rebuild_menu, apply_screen).chain(),
        )
        .add_systems(
            Update,
            (
                button_colors,
                update_values,
                show_pause_button,
                apply_audio_settings,
            ),
        );
    }
}

fn play_sound(commands: &mut Commands, assets: &AssetServer, path: &'static str) {
    commands.spawn((
        UiSound,
        AudioPlayer::new(assets.load(path)),
        PlaybackSettings::DESPAWN,
    ));
}

/// Escape (and the Android back button) pauses, resumes and backs out.
fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut screen: ResMut<Screen>,
    from: Res<SettingsFrom>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    let (next, sound) = match *screen {
        Screen::Playing => (Screen::Paused, CLICK),
        Screen::Paused => (Screen::Playing, CONFIRM),
        Screen::Settings => (from.0, BACK),
        Screen::Credits => (Screen::MainMenu, BACK),
        Screen::EditLayout => (Screen::Settings, BACK),
        Screen::MainMenu => return,
    };
    play_sound(&mut commands, &assets, sound);
    *screen = next;
}

fn handle_buttons(
    time: Res<Time<Real>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut buttons: Query<(&Interaction, &Action, &mut Hold)>,
    mut screen: ResMut<Screen>,
    mut from: ResMut<SettingsFrom>,
    mut settings: ResMut<Settings>,
    mut look: ResMut<LookScale>,
    mut page: ResMut<CreditsPage>,
    mut exit: EventWriter<AppExit>,
) {
    for (interaction, action, mut hold) in &mut buttons {
        let fire = if *interaction == Interaction::Pressed {
            if hold.held {
                hold.next -= time.delta_secs();
                // Only the step buttons repeat.
                let again = matches!(action, Action::Step(..)) && hold.next <= 0.0;
                if again {
                    hold.next = REPEAT_EVERY;
                }
                again
            } else {
                hold.held = true;
                hold.next = REPEAT_DELAY;
                true
            }
        } else {
            hold.held = false;
            false
        };
        if !fire {
            continue;
        }
        let sound = match *action {
            Action::Play | Action::DoneEditing => CONFIRM,
            Action::Back | Action::MainMenu => BACK,
            _ => CLICK,
        };
        play_sound(&mut commands, &assets, sound);
        match *action {
            Action::Play => *screen = Screen::Playing,
            Action::Pause => *screen = Screen::Paused,
            Action::OpenSettings => {
                from.0 = *screen;
                *screen = Screen::Settings;
            }
            Action::OpenCredits => {
                page.0 = 0;
                *screen = Screen::Credits;
            }
            Action::Page(dir) => {
                let last = page_count() - 1;
                page.0 = (page.0 as i64 + i64::from(dir)).clamp(0, last as i64) as usize;
            }
            Action::Back => *screen = from.0,
            Action::MainMenu => *screen = Screen::MainMenu,
            Action::Quit => {
                exit.write(AppExit::Success);
            }
            Action::Step(setting, dir) => setting.step(dir, &mut settings, &mut look),
            Action::Toggle(setting) => setting.step(1.0, &mut settings, &mut look),
            Action::EditLayout => *screen = Screen::EditLayout,
            Action::DoneEditing => *screen = Screen::Settings,
            Action::ResetLayout => settings.touch_layout.reset_positions(),
        }
        // One press does one thing: the screens are rebuilt next.
        if !matches!(
            action,
            Action::Step(..) | Action::Toggle(_) | Action::ResetLayout | Action::Page(_)
        ) {
            break;
        }
    }
}

/// Stops the game's clock, the sounds and the mouse capture while a menu is up.
fn apply_screen(
    screen: Res<Screen>,
    mut time: ResMut<Time<Virtual>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut sinks: Query<&mut AudioSink, (Without<Music>, Without<UiSound>)>,
) {
    if !screen.is_changed() {
        return;
    }
    if *screen == Screen::Playing {
        time.unpause();
        for mut sink in &mut sinks {
            sink.play();
        }
        if !cfg!(target_os = "android") {
            // Windows cannot lock the cursor in place, but confining it still gives raw movement.
            window.cursor_options.grab_mode = if cfg!(windows) {
                CursorGrabMode::Confined
            } else {
                CursorGrabMode::Locked
            };
            window.cursor_options.visible = false;
        }
    } else {
        time.pause();
        for mut sink in &mut sinks {
            sink.pause();
        }
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    }
}

/// Master and effects volume apply to every sound that starts from now on; the looping
/// ambience and the music set theirs themselves.
fn apply_audio_settings(settings: Res<Settings>, mut global: ResMut<GlobalVolume>) {
    if settings.is_changed() {
        global.volume = Volume::Linear(settings.master * settings.effects);
    }
}

fn button_colors(
    mut buttons: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Action>)>,
) {
    for (interaction, mut color) in &mut buttons {
        color.0 = match interaction {
            Interaction::Pressed => PRESSED,
            Interaction::Hovered => HOVER,
            Interaction::None => Color::NONE,
        };
    }
}

fn update_values(
    settings: Res<Settings>,
    look: Res<LookScale>,
    mut values: Query<(&Value, &mut Text)>,
) {
    if !(settings.is_changed() || look.is_changed()) {
        return;
    }
    for (value, mut text) in &mut values {
        let shown = value.0.show(&settings, &look);
        if text.0 != shown {
            text.0 = shown;
        }
    }
}

fn show_pause_button(
    touch: Res<TouchShown>,
    mut buttons: Query<&mut Visibility, With<PauseButton>>,
) {
    for mut visibility in &mut buttons {
        visibility.set_if_neq(if touch.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

// ---- Building the screens -------------------------------------------------------------

fn rebuild_menu(
    mut commands: Commands,
    screen: Res<Screen>,
    roots: Query<Entity, With<MenuRoot>>,
    window: Single<&Window, With<PrimaryWindow>>,
    settings: Res<Settings>,
    look: Res<LookScale>,
    page: Res<CreditsPage>,
) {
    if !(screen.is_changed() || page.is_changed()) {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    // Sizes are for a phone about 450 logical pixels tall; bigger screens scale up.
    let s = (window.height() / 450.0).clamp(0.9, 1.6);
    match *screen {
        Screen::MainMenu => list_screen(
            &mut commands,
            s,
            "RADDEAD",
            "TEST ROOM",
            0.9,
            &[
                ("PLAY", Action::Play),
                ("SETTINGS", Action::OpenSettings),
                ("CREDITS", Action::OpenCredits),
                ("QUIT", Action::Quit),
            ],
        ),
        Screen::Paused => list_screen(
            &mut commands,
            s,
            "PAUSED",
            "",
            0.7,
            &[
                ("RESUME", Action::Play),
                ("SETTINGS", Action::OpenSettings),
                ("MAIN MENU", Action::MainMenu),
            ],
        ),
        Screen::Settings => settings_screen(&mut commands, s, &settings, &look),
        Screen::EditLayout => edit_screen(&mut commands, s),
        Screen::Credits => credits_screen(&mut commands, s, page.0),
        Screen::Playing => {
            commands
                .spawn((
                    MenuRoot,
                    PauseButton,
                    Button,
                    Action::Pause,
                    Hold::default(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(10.0),
                        top: Val::Px(10.0),
                        width: Val::Px(34.0 * s),
                        height: Val::Px(34.0 * s),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BorderRadius::all(Val::Px(6.0)),
                    Visibility::Hidden,
                    GlobalZIndex(10),
                ))
                .with_children(|p| {
                    p.spawn(label("II", 18.0 * s, Color::srgba(1.0, 1.0, 1.0, 0.7)));
                });
        }
    }
}

fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(color),
    )
}

/// A button made of text: transparent until hovered or pressed.
fn text_button(p: &mut ChildSpawnerCommands, text: &str, size: f32, action: Action, pad: f32) {
    p.spawn((
        Button,
        action,
        Hold::default(),
        Node {
            padding: UiRect::axes(Val::Px(pad), Val::Px(pad * 0.35)),
            margin: UiRect::bottom(Val::Px(pad * 0.2)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderRadius::all(Val::Px(4.0)),
    ))
    .with_children(|p| {
        p.spawn(label(text, size, BRIGHT));
    });
}

/// The main menu and the pause menu: a title and a column of buttons at the left.
fn list_screen(
    commands: &mut Commands,
    s: f32,
    title: &str,
    subtitle: &str,
    shade: f32,
    items: &[(&str, Action)],
) {
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(Val::Percent(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.025, 0.025, shade)),
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            p.spawn(label(title, 46.0 * s, BRIGHT));
            if !subtitle.is_empty() {
                p.spawn(label(subtitle, 13.0 * s, TEXT));
            }
            p.spawn(Node {
                height: Val::Px(26.0 * s),
                ..default()
            });
            for (text, action) in items {
                text_button(p, text, 21.0 * s, *action, 10.0 * s);
            }
        });
}

/// `-  value  +` for one setting.
fn step_row(
    p: &mut ChildSpawnerCommands,
    s: f32,
    setting: Setting,
    settings: &Settings,
    look: &LookScale,
) {
    p.spawn(Node {
        width: Val::Px(360.0 * s),
        margin: UiRect::bottom(Val::Px(7.0 * s)),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|p| {
        p.spawn(label(setting.label(), 15.0 * s, TEXT));
        p.spawn(Node {
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|p| {
            let square = |p: &mut ChildSpawnerCommands, text: &str, dir: f32| {
                p.spawn((
                    Button,
                    Action::Step(setting, dir),
                    Hold::default(),
                    Node {
                        width: Val::Px(32.0 * s),
                        height: Val::Px(32.0 * s),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BorderRadius::all(Val::Px(4.0)),
                ))
                .with_children(|p| {
                    p.spawn(label(text, 20.0 * s, BRIGHT));
                });
            };
            square(p, "-", -1.0);
            p.spawn(Node {
                width: Val::Px(62.0 * s),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Value(setting),
                    label(&setting.show(settings, look), 16.0 * s, ACCENT),
                ));
            });
            square(p, "+", 1.0);
        });
    });
}

fn heading(p: &mut ChildSpawnerCommands, s: f32, text: &str) {
    p.spawn((
        label(text, 13.0 * s, TEXT),
        Node {
            margin: UiRect::new(
                Val::Px(0.0),
                Val::Px(0.0),
                Val::Px(10.0 * s),
                Val::Px(6.0 * s),
            ),
            ..default()
        },
    ));
}

fn settings_screen(commands: &mut Commands, s: f32, settings: &Settings, look: &LookScale) {
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Percent(5.0), Val::Px(14.0 * s)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.025, 0.025, 0.96)),
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            p.spawn(label("SETTINGS", 30.0 * s, BRIGHT));
            p.spawn(Node {
                column_gap: Val::Px(40.0 * s),
                margin: UiRect::top(Val::Px(8.0 * s)),
                ..default()
            })
            .with_children(|p| {
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|p| {
                    heading(p, s, "CONTROLS");
                    for setting in [
                        Setting::TouchLook,
                        Setting::Mouse,
                        Setting::TouchSize,
                        Setting::TouchVisibility,
                    ] {
                        step_row(p, s, setting, settings, look);
                    }
                    text_button(
                        p,
                        "EDIT TOUCH LAYOUT",
                        15.0 * s,
                        Action::EditLayout,
                        6.0 * s,
                    );
                });
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|p| {
                    heading(p, s, "AUDIO");
                    for setting in [Setting::Master, Setting::Effects, Setting::Music] {
                        step_row(p, s, setting, settings, look);
                    }
                    heading(p, s, "PICTURE");
                    step_row(p, s, Setting::Quality, settings, look);
                    heading(p, s, "DEVELOPER");
                    p.spawn((
                        Button,
                        Action::Toggle(Setting::Developer),
                        Hold::default(),
                        Node {
                            width: Val::Px(360.0 * s),
                            padding: UiRect::axes(Val::Px(6.0 * s), Val::Px(6.0 * s)),
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        BorderRadius::all(Val::Px(4.0)),
                    ))
                    .with_children(|p| {
                        p.spawn(label("Developer mode (show all settings)", 15.0 * s, TEXT));
                        p.spawn((
                            Value(Setting::Developer),
                            label(&Setting::Developer.show(settings, look), 16.0 * s, ACCENT),
                        ));
                    });
                });
            });
            p.spawn(Node {
                margin: UiRect::top(Val::Px(14.0 * s)),
                ..default()
            })
            .with_children(|p| {
                text_button(p, "BACK", 20.0 * s, Action::Back, 10.0 * s);
            });
        });
}

/// The touch controls stay on screen and can be dragged; this only adds the buttons to finish.
fn edit_screen(commands: &mut Commands, s: f32) {
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(12.0 * s)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.025, 0.025, 0.7)),
                BorderRadius::all(Val::Px(8.0)),
            ))
            .with_children(|p| {
                p.spawn(label("Drag a button to move it", 16.0 * s, TEXT));
                p.spawn(Node {
                    column_gap: Val::Px(12.0 * s),
                    margin: UiRect::top(Val::Px(8.0 * s)),
                    ..default()
                })
                .with_children(|p| {
                    text_button(p, "DONE", 18.0 * s, Action::DoneEditing, 10.0 * s);
                    text_button(p, "RESET", 18.0 * s, Action::ResetLayout, 10.0 * s);
                });
            });
        });
}

/// The credits, a few entries to a page.
fn credits_screen(commands: &mut Commands, s: f32, page: usize) {
    let last = page_count() - 1;
    let page = page.min(last);
    commands
        .spawn((
            MenuRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Percent(5.0), Val::Px(14.0 * s)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.025, 0.025, 0.96)),
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            p.spawn(label("CREDITS", 30.0 * s, BRIGHT));
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                margin: UiRect::top(Val::Px(8.0 * s)),
                ..default()
            })
            .with_children(|p| {
                for credit in CREDITS.iter().skip(page * PER_PAGE).take(PER_PAGE) {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        margin: UiRect::bottom(Val::Px(9.0 * s)),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn(label(credit.name, 16.0 * s, BRIGHT));
                        p.spawn(label(
                            &format!("by {}  ({})", credit.author, credit.license),
                            13.0 * s,
                            ACCENT,
                        ));
                        p.spawn(label(credit.used_for, 12.0 * s, TEXT));
                    });
                }
            });
            p.spawn(Node {
                margin: UiRect::top(Val::Px(6.0 * s)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(14.0 * s),
                ..default()
            })
            .with_children(|p| {
                text_button(p, "BACK", 20.0 * s, Action::MainMenu, 10.0 * s);
                text_button(p, "<", 20.0 * s, Action::Page(-1), 12.0 * s);
                p.spawn(label(
                    &format!("{} / {}", page + 1, last + 1),
                    15.0 * s,
                    TEXT,
                ));
                text_button(p, ">", 20.0 * s, Action::Page(1), 12.0 * s);
            });
        });
}
