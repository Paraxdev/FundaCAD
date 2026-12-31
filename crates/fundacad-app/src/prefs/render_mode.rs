//! FundaCAD 1's Rendering mode (renderPrefs.ts): one choice over its two stored flags, performanceMode and
//! potatoMode, so a person never sets both. The viewport reads it each frame, viewport/power.rs.

use gpui::App;

use crate::settings;

#[cfg(test)]
#[path = "render_mode_tests.rs"]
mod tests;

const PERFORMANCE_KEY: &str = "performanceMode";
const POTATO_KEY: &str = "potatoMode";
/// Whether this computer is known to be slow, which makes it Performance until the user picks a mode.
const SLOW_KEY: &str = "slowComputer";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Normal,
    Performance,
    Potato,
}

impl RenderMode {
    pub const ALL: [RenderMode; 3] = [RenderMode::Normal, RenderMode::Performance, RenderMode::Potato];

    pub fn id(self) -> &'static str {
        match self {
            RenderMode::Normal => "normal",
            RenderMode::Performance => "performance",
            RenderMode::Potato => "potato",
        }
    }

    /// Potato includes performance, so both flags on read as Potato.
    pub fn from_flags(performance: bool, potato: bool) -> Self {
        match (performance, potato) {
            (_, true) => RenderMode::Potato,
            (true, false) => RenderMode::Performance,
            (false, false) => RenderMode::Normal,
        }
    }

    /// (performanceMode, potatoMode).
    pub fn flags(self) -> (bool, bool) {
        (self == RenderMode::Performance, self == RenderMode::Potato)
    }
}

fn flags() -> [Option<bool>; 2] {
    [PERFORMANCE_KEY, POTATO_KEY].map(settings::read::<bool>)
}

/// Whether the user ever picked a mode, Normal included.
pub fn chosen() -> bool {
    flags().iter().any(Option::is_some)
}

pub fn current() -> RenderMode {
    match flags() {
        [None, None] if known_slow() => RenderMode::Performance,
        [performance, potato] => RenderMode::from_flags(performance.unwrap_or(false), potato.unwrap_or(false)),
    }
}

fn known_slow() -> bool {
    settings::read(SLOW_KEY).unwrap_or(false)
}

pub fn note_slow(slow: bool) {
    if slow != known_slow() {
        settings::write(SLOW_KEY, &slow);
    }
}

pub fn set(mode: RenderMode, cx: &mut App) {
    for (key, on) in writes(mode) {
        settings::write(key, &on);
    }
    if cx.has_global::<crate::theme::ThemeState>() {
        crate::theme::update(cx, |s, _| s.glass = mode != RenderMode::Potato);
    }
    cx.refresh_windows();
}

/// The flag turned on comes first, so a reader between the two writes never sees Normal.
fn writes(mode: RenderMode) -> [(&'static str, bool); 2] {
    let (performance, potato) = mode.flags();
    let mut writes = [(PERFORMANCE_KEY, performance), (POTATO_KEY, potato)];
    writes.sort_by_key(|(_, on)| !on);
    writes
}
