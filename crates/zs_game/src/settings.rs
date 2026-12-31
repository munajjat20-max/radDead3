//! What the player can change (sensitivity, touch controls, volume, developer mode) and which
//! screen the game is on. The menus in `menu.rs` edit these; other systems only read them.

use bevy::prelude::*;
use zs_core::{TOUCH_SIZE_RANGE, TouchTweaks};

use crate::touch::LookScale;

/// Which screen is up. Only `Playing` runs the game.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    MainMenu,
    Playing,
    Paused,
    Settings,
    Credits,
    /// Dragging the touch buttons to where the player wants them.
    EditLayout,
}

/// Where the settings screen goes back to: the main menu or the pause menu.
#[derive(Resource)]
pub struct SettingsFrom(pub Screen);

/// Run condition: the game is running (no menu is up).
pub fn playing(screen: Res<Screen>) -> bool {
    *screen == Screen::Playing
}

/// Run condition: the touch layout is being edited.
pub fn editing(screen: Res<Screen>) -> bool {
    *screen == Screen::EditLayout
}

/// Run condition: developer mode is on.
pub fn developer(settings: Res<Settings>) -> bool {
    settings.developer
}

/// How sharp and how heavy the picture is (see `mobile.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Low,
    Medium,
    High,
}

impl Quality {
    const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];
}

/// The settings that are not already a resource of their own (touch look speed is `LookScale`).
#[derive(Resource, Clone)]
pub struct Settings {
    /// Multiplies the mouse's turning speed.
    pub mouse: f32,
    /// How visible the touch buttons are, 1 as designed.
    pub touch_visibility: f32,
    /// Size and place of the touch buttons.
    pub touch_layout: TouchTweaks,
    pub master: f32,
    pub effects: f32,
    pub music: f32,
    pub quality: Quality,
    /// Shows the debug text and every current setting on screen.
    pub developer: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mouse: 1.0,
            touch_visibility: 1.0,
            touch_layout: TouchTweaks::default(),
            master: 0.8,
            effects: 1.0,
            music: 0.7,
            quality: if cfg!(target_os = "android") { Quality::Medium } else { Quality::High },
            developer: false,
        }
    }
}

/// One row of the settings screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    TouchLook,
    Mouse,
    TouchSize,
    TouchVisibility,
    Master,
    Effects,
    Music,
    Quality,
    Developer,
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Self::TouchLook => "Touch look sensitivity",
            Self::Mouse => "Mouse sensitivity",
            Self::TouchSize => "Touch button size",
            Self::TouchVisibility => "Touch button visibility",
            Self::Master => "Master volume",
            Self::Effects => "Effects volume",
            Self::Music => "Music volume",
            Self::Quality => "Picture quality",
            Self::Developer => "Developer mode",
        }
    }

    /// Lowest value, highest value and the size of one step.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Self::TouchLook => (0.5, 12.0, 0.5),
            Self::Mouse => (0.2, 3.0, 0.1),
            Self::TouchSize => (TOUCH_SIZE_RANGE.0, TOUCH_SIZE_RANGE.1, 0.1),
            Self::TouchVisibility => (0.2, 2.0, 0.2),
            Self::Master | Self::Effects | Self::Music => (0.0, 1.0, 0.05),
            Self::Quality => (0.0, 2.0, 1.0),
            Self::Developer => (0.0, 1.0, 1.0),
        }
    }

    fn get(self, settings: &Settings, look: &LookScale) -> f32 {
        match self {
            Self::TouchLook => look.0,
            Self::Mouse => settings.mouse,
            Self::TouchSize => settings.touch_layout.size,
            Self::TouchVisibility => settings.touch_visibility,
            Self::Master => settings.master,
            Self::Effects => settings.effects,
            Self::Music => settings.music,
            Self::Quality => f32::from(settings.quality as u8),
            Self::Developer => f32::from(u8::from(settings.developer)),
        }
    }

    fn set(self, value: f32, settings: &mut Settings, look: &mut LookScale) {
        match self {
            Self::TouchLook => look.0 = value,
            Self::Mouse => settings.mouse = value,
            Self::TouchSize => settings.touch_layout.size = value,
            Self::TouchVisibility => settings.touch_visibility = value,
            Self::Master => settings.master = value,
            Self::Effects => settings.effects = value,
            Self::Music => settings.music = value,
            Self::Quality => settings.quality = Quality::ALL[value as usize],
            Self::Developer => settings.developer = value > 0.5,
        }
    }

    /// The number the player sees.
    pub fn show(self, settings: &Settings, look: &LookScale) -> String {
        let value = self.get(settings, look);
        match self {
            Self::TouchLook => format!("{value:.1}"),
            Self::Mouse => format!("{value:.1}"),
            Self::TouchSize => format!("{value:.1}x"),
            Self::TouchVisibility | Self::Master | Self::Effects | Self::Music => {
                format!("{:.0}%", value * 100.0)
            }
            Self::Quality => format!("{:?}", settings.quality),
            Self::Developer => (if value > 0.5 { "ON" } else { "OFF" }).to_string(),
        }
    }

    /// Moves the value one step up (`dir` positive) or down, within its range.
    pub fn step(self, dir: f32, settings: &mut Settings, look: &mut LookScale) {
        let (low, high, step) = self.range();
        let moved = self.get(settings, look) + step * dir.signum();
        // Rounding to the step keeps 0.1 + 0.1 + 0.1 from drifting to 0.30000001.
        let value = ((moved / step).round() * step).clamp(low, high);
        self.set(value, settings, look);
    }

    /// Flips a boolean/two-state setting between its low and high values.
    pub fn toggle(self, settings: &mut Settings, look: &mut LookScale) {
        let dir = if self.get(settings, look) > 0.5 { -1.0 } else { 1.0 };
        self.step(dir, settings, look);
    }
}
