//! How a phone's or tablet's screen turns, chosen in Preferences on Android. The window follows at once, the app itself
//! keeps running through a turn.

use gpui::App;

use crate::settings;

#[cfg(test)]
#[path = "rotation_tests.rs"]
mod tests;

const KEY: &str = "screenRotation";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Rotation {
    /// Sideways on a phone, free on a tablet.
    #[default]
    Automatic,
    Landscape,
    Portrait,
    Device,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [Rotation::Automatic, Rotation::Landscape, Rotation::Portrait, Rotation::Device];

    pub fn id(self) -> &'static str {
        match self {
            Rotation::Automatic => "automatic",
            Rotation::Landscape => "landscape",
            Rotation::Portrait => "portrait",
            Rotation::Device => "device",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Rotation::Automatic => "sync",
            Rotation::Landscape => "screenLandscape",
            Rotation::Portrait => "screenPortrait",
            Rotation::Device => "screenTurn",
        }
    }
}

pub fn current() -> Rotation {
    let stored = settings::read::<String>(KEY).unwrap_or_default();
    Rotation::ALL.into_iter().find(|r| r.id() == stored).unwrap_or_default()
}

pub fn set(rotation: Rotation, cx: &mut App) {
    settings::write(KEY, &rotation.id());
    apply();
    cx.refresh_windows();
}

/// Turns the screen as the setting says, at the start and on a change.
pub fn apply() {
    #[cfg(target_os = "android")]
    gpui_android::set_rotation(match current() {
        Rotation::Automatic => gpui_android::Rotation::Automatic,
        Rotation::Landscape => gpui_android::Rotation::Landscape,
        Rotation::Portrait => gpui_android::Rotation::Portrait,
        Rotation::Device => gpui_android::Rotation::Device,
    });
}
