//! Preferences: what FundaCAD 1's PreferencesDialog set that FundaCAD 2 has something behind, kept in the settings
//! store under FundaCAD 1's names and applied the moment it changes.

pub mod announcements;
pub mod comfort;
pub mod direct_edit;
pub mod label_size;
mod language;
pub mod lighter;
mod limit_card;
pub mod mcp;
pub mod navigation;
pub mod own_color;
pub mod quick_measure;
pub mod radial;
pub mod render_mode;
pub mod rotation;
pub mod shortcuts;
pub mod spoken_units;
#[cfg(test)]
#[path = "appearance_tests.rs"]
mod tests;
pub mod units;
mod view;

use gpui::*;

use crate::commands::{self, register, Group, Run};
use crate::i18n::{self, tr, Label};
use crate::overlay::Toast;
use crate::settings;
use crate::theme::{self, custom, Contrast, Theme};
use crate::viewport::look::Tangent;

use own_color::Own;
#[cfg(feature = "shot")]
pub use view::scroll_for_shot;
pub(crate) use view::{checkbox, chip, key_slider, row};
pub use view::{open_at, view, Page};

pub const SIZES: [u32; 8] = [80, 90, 100, 110, 125, 150, 175, 200];
const SIZE_KEY: &str = "interfaceSize";
const THEME_KEY: &str = "theme";
const CONTRAST_KEY: &str = "contrast";
const ANIMATIONS_KEY: &str = "animations";
const TARGETS_KEY: &str = "largeTargets";
const SOLID_KEY: &str = "solidPanels";
/// What Reset on the Accessibility page drops.
const ACCESS_KEYS: [&str; 11] = [
    announcements::KEY,
    CONTRAST_KEY,
    SOLID_KEY,
    ANIMATIONS_KEY,
    TARGETS_KEY,
    crate::viewport::dwell::DWELL_KEY,
    commands::SINGLE_KEYS,
    crate::overlay::NOTICE_TIME_KEY,
    label_size::KEY,
    comfort::KEY,
    spoken_units::KEY,
];
const BACKGROUND_KEY: &str = "background";
const TANGENT_KEY: &str = "tangentEdges";

/// A stored size that is not one of SIZES snaps to the nearest one.
pub fn as_size(v: Option<f64>) -> u32 {
    let Some(v) = v.filter(|v| v.is_finite()) else { return 100 };
    SIZES.into_iter().min_by(|a, b| (f64::from(*a) - v).abs().total_cmp(&(f64::from(*b) - v).abs())).unwrap_or(100)
}

/// The size one step larger or smaller, held at the ends.
pub fn step(size: u32, up: bool) -> u32 {
    let at = SIZES.iter().position(|s| *s == as_size(Some(f64::from(size)))).unwrap_or(2);
    let to = if up { (at + 1).min(SIZES.len() - 1) } else { at.saturating_sub(1) };
    SIZES[to]
}

pub fn size() -> u32 {
    as_size(settings::read(SIZE_KEY))
}

/// Zooms the window to the stored size.
pub fn apply_size(window: &mut Window, cx: &mut App) {
    window.set_ui_zoom(size() as f32 / 100., cx);
}

pub fn set_size(size: u32, window: &mut Window, cx: &mut App) {
    settings::write(SIZE_KEY, &as_size(Some(f64::from(size))));
    apply_size(window, cx);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    Theme,
    Dark,
    Grey,
    Light,
    /// The room or panorama that lights the model, before the colour chosen last.
    Environment,
}

impl Background {
    pub const ALL: [Background; 5] =
        [Background::Theme, Background::Dark, Background::Grey, Background::Light, Background::Environment];

    pub fn id(self) -> &'static str {
        match self {
            Background::Theme => "theme",
            Background::Dark => "dark",
            Background::Grey => "grey",
            Background::Light => "light",
            Background::Environment => "environment",
        }
    }

    pub fn parse(v: Option<&str>) -> Background {
        Self::ALL.into_iter().find(|b| Some(b.id()) == v).unwrap_or(Background::Theme)
    }

    /// FundaCAD 1's BACKGROUND_COLOR, None for the theme's own.
    pub fn rgb(self) -> Option<[u8; 3]> {
        match self {
            Background::Theme | Background::Environment => None,
            Background::Dark => Some([0x0e, 0x10, 0x13]),
            Background::Grey => Some([0x4a, 0x4f, 0x57]),
            Background::Light => Some([0xd8, 0xdb, 0xe0]),
        }
    }
}

/// FundaCAD 1's own key for showing the environment, beside the colour it stands in front of.
const ENV_BACKGROUND_KEY: &str = "envBackground";

pub fn background() -> Background {
    if settings::read::<bool>(ENV_BACKGROUND_KEY).unwrap_or(false) {
        return Background::Environment;
    }
    backdrop_colour()
}

/// The colour chosen last, which stands behind the model while the environment does not.
pub fn backdrop_colour() -> Background {
    Background::parse(settings::read::<String>(BACKGROUND_KEY).as_deref())
}

pub fn set_background(b: Background, cx: &mut App) {
    settings::write(ENV_BACKGROUND_KEY, &(b == Background::Environment));
    if b == Background::Environment {
        cx.refresh_windows();
    } else {
        set_backdrop_colour(b, cx);
    }
}

/// Sets the colour alone, the environment stays in front of it while it is shown.
pub fn set_backdrop_colour(b: Background, cx: &mut App) {
    settings::write(BACKGROUND_KEY, &b.id());
    cx.refresh_windows();
}

/// What the viewport is drawn against.
pub fn viewport_bg(t: &Theme) -> [u8; 3] {
    backdrop_colour().rgb().unwrap_or_else(|| t.viewport_bg.bytes())
}

pub fn tangent_id(t: Tangent) -> &'static str {
    match t {
        Tangent::Show => "show",
        Tangent::Faint => "faint",
        Tangent::Hide => "hide",
    }
}

pub fn parse_tangent(v: Option<&str>) -> Tangent {
    Tangent::ALL.into_iter().find(|t| Some(tangent_id(*t)) == v).unwrap_or_default()
}

pub fn tangent() -> Tangent {
    parse_tangent(settings::read::<String>(TANGENT_KEY).as_deref())
}

pub fn set_tangent(t: Tangent, cx: &mut App) {
    settings::write(TANGENT_KEY, &tangent_id(t));
    t.set();
    cx.refresh_windows();
}

/// Adds an uploaded palette, keeps its file and switches to it, as FundaCAD 1 does after an upload.
pub fn add_theme(file_text: &str, file_name: &str, cx: &mut App) -> Result<(), custom::Problem> {
    let dir = custom::dir().ok_or_else(|| custom::Problem::Io(i18n::t("prefs.theme.noFolder")))?;
    let (theme, stored) = custom::parse(file_text, file_name, &custom::stored_ids(&dir))?;
    custom::store_in(&dir, &theme.id, &stored)?;
    let id = theme.id.clone();
    theme::update(cx, |_, list| list.push(theme));
    set_theme(cx, |s| s.choice = id);
    Ok(())
}

/// `path` ending in .css, which a save dialog may have left off.
fn css_path(path: &std::path::Path) -> std::path::PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("css")) {
        return path.to_path_buf();
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.css"))
}

/// Writes the theme in use, with the person's own colors in it, to `path`, whose name becomes the theme's.
pub fn export_theme(path: &std::path::Path, cx: &App) -> Result<(), custom::Problem> {
    let theme = theme::state(cx).exported();
    let name = path.file_stem().map_or(theme.label, |s| s.to_string_lossy().into_owned());
    std::fs::write(path, custom::write_css(&name, theme.mode, &theme.palette))
        .map_err(|e| custom::Problem::Io(e.to_string()))
}

/// Moves a stored theme that left the list to what took its place, before the theme is first read.
pub fn move_retired_theme() {
    let Some(choice) = settings::read::<String>(THEME_KEY) else { return };
    let Some(moved) = theme::retired::moved(&choice, custom::dir().as_deref()) else { return };
    log::info!("the stored theme {choice} is now {}", moved.choice);
    if moved.accent.is_some() && Own::Accent.stored().is_none() {
        Own::Accent.store(moved.accent);
    }
    settings::write(THEME_KEY, &moved.choice);
}

/// Removes an uploaded palette and its file, the theme falling back to System when it was the one in use.
pub fn remove_theme(id: &str, cx: &mut App) {
    if let Some(dir) = custom::dir() {
        if let Err(e) = custom::remove_from(&dir, id) {
            log::warn!("the theme file {id} was not removed: {e}");
        }
    }
    let gone = id.to_string();
    theme::update(cx, |_, list| list.retain(|c| c.id != gone));
    if theme::state(cx).settings().choice == id {
        set_theme(cx, |s| s.choice = theme::SYSTEM_ID.into());
    }
}

pub fn contrast_id(c: Contrast) -> &'static str {
    match c {
        Contrast::System => "system",
        Contrast::Standard => "standard",
        Contrast::More => "more",
        Contrast::Maximum => "maximum",
    }
}

/// The theme settings from what was stored, anything unreadable at its default. Animations never set follow the OS
/// reduce motion preference, as in ui/motion.ts.
pub fn theme_from(
    choice: Option<String>,
    contrast: Option<&str>,
    animations: Option<&str>,
    targets: Option<bool>,
    solid: Option<bool>,
    os_reduces_motion: bool,
) -> theme::Settings {
    let d = theme::Settings::default();
    theme::Settings {
        choice: choice.filter(|c| !c.is_empty()).unwrap_or(d.choice),
        contrast: [Contrast::System, Contrast::Standard, Contrast::More, Contrast::Maximum]
            .into_iter()
            .find(|c| Some(contrast_id(*c)) == contrast)
            .unwrap_or(d.contrast),
        motion: match animations {
            Some("on") => true,
            Some("off") => false,
            _ => !os_reduces_motion,
        },
        large_targets: targets.unwrap_or(d.large_targets),
        glass: d.glass,
        solid: solid.unwrap_or(d.solid),
        ..d
    }
}

pub fn theme_settings() -> theme::Settings {
    let contrast: Option<String> = settings::read(CONTRAST_KEY);
    let animations: Option<String> = settings::read(ANIMATIONS_KEY);
    let glass = render_mode::current() != render_mode::RenderMode::Potato;
    theme::Settings {
        glass,
        accent: Own::Accent.stored(),
        select: Own::Select.stored(),
        ..theme_from(
            settings::read(THEME_KEY),
            contrast.as_deref(),
            animations.as_deref(),
            settings::read(TARGETS_KEY),
            settings::read(SOLID_KEY),
            theme::read_os_reduces_motion(),
        )
    }
}

/// Applies a theme change and stores what it changed, so animations and contrast left alone keep following the OS.
pub fn set_theme(cx: &mut App, f: impl FnOnce(&mut theme::Settings)) {
    let old = theme::state(cx).settings().clone();
    theme::update(cx, |s, _| f(s));
    let s = theme::state(cx).settings().clone();
    settings::write(THEME_KEY, &s.choice);
    if s.contrast != old.contrast {
        settings::write(CONTRAST_KEY, &contrast_id(s.contrast));
    }
    if s.motion != old.motion {
        settings::write(ANIMATIONS_KEY, &if s.motion { "on" } else { "off" });
    }
    if s.large_targets != old.large_targets {
        settings::write(TARGETS_KEY, &s.large_targets);
    }
    if s.solid != old.solid {
        settings::write(SOLID_KEY, &s.solid);
    }
}

/// Whether the Accessibility page holds a choice Reset would drop.
pub fn access_chosen() -> bool {
    ACCESS_KEYS.into_iter().any(settings::is_set)
}

/// The choices of the Accessibility page that help with a screen reader.
pub fn preset_for_speech(cx: &mut App) {
    settings::set(cx, announcements::KEY, &announcements::Level::Verbose.id());
    settings::set(cx, crate::overlay::NOTICE_TIME_KEY, &crate::overlay::NoticeTime::UntilDismissed.id());
    commands::set_single_keys(cx, false);
    set_theme(cx, |s| s.solid = true);
    cx.refresh_windows();
}

/// Every choice of the Accessibility page back to its default.
pub fn reset_access(cx: &mut App) {
    settings::remove(&ACCESS_KEYS);
    comfort::apply(cx);
    theme::update(cx, |s, _| *s = theme::Settings { choice: s.choice.clone(), ..theme_settings() });
    crate::viewport::dwell::apply_stored();
    commands::bind(cx);
    cx.refresh_windows();
}

/// Every setting back to its default, applied at once. Returns where the old settings were copied to.
pub fn reset_all(window: &mut Window, cx: &mut App) -> Result<std::path::PathBuf, String> {
    let backup = settings::reset()?;
    if !crate::diag::logfile::overridden() {
        crate::diag::logfile::set_level(Default::default());
    }
    theme::update(cx, |s, _| *s = theme_settings());
    apply_size(window, cx);
    comfort::apply(cx);
    apply_stored();
    rotation::apply();
    crate::viewport::trace::worker::set_pref(crate::viewport::trace::prefs::TracePrefs::load().tracer);
    commands::bind(cx);
    crate::diag::updater::forget(cx);
    crate::engine::limits::pass_on();
    *crate::shell::transfer::prefs() = crate::shell::transfer::TransferPrefs::load();
    if let Some(viewport) = crate::files::current(cx).map(|f| f.read(cx).viewport().clone()) {
        viewport.update(cx, |v, cx| v.reload_display(cx));
    }
    cx.refresh_windows();
    Ok(backup)
}

/// What a reset did, with the backup a click away.
pub fn reset_toast(done: Result<std::path::PathBuf, String>) -> Toast {
    match done {
        Ok(backup) => Toast::info(tr!("startChoice.reset", backup = backup.display().to_string())).with_action(
            "open",
            i18n::t("files.showInFolder"),
            move |_, cx| cx.reveal_path(&backup),
        ),
        Err(e) => Toast::error(tr!("prefs.resetAll.failed", error = e)),
    }
}

/// The settings that hold a value of their own beside the store.
fn apply_stored() {
    navigation::apply();
    direct_edit::apply();
    quick_measure::apply();
    crate::viewport::dwell::apply_stored();
    crate::viewport::apply_stored_fov();
    tangent().set();
}

/// The Preferences command and the interface size keys, which FundaCAD 1 held outside the key table.
pub fn install(cx: &mut App) {
    apply_stored();
    register(cx, "preferences", Label::Command("command.preferences"), Group::Edit, view::open);
    register(
        cx,
        "accessibility-settings",
        Label::Command("command.accessibilitySettings"),
        Group::Edit,
        |window, cx| view::open_at(Page::Access, window, cx),
    );
    register(cx, "shortcut-help", Label::Command("command.shortcutHelp"), Group::Help, shortcuts::toggle);
    #[cfg(feature = "shot")]
    for page in Page::ALL {
        let id: &'static str = format!("shot-prefs-{}", page.slug()).leak();
        register(cx, id, id, Group::Edit, move |w, cx| match page {
            Page::Shortcuts => shortcuts::toggle(w, cx),
            _ => view::open_at(page, w, cx),
        });
    }
    type To = fn(u32) -> u32;
    let sizes: [(&'static str, &'static str, To); 3] = [
        ("interface-larger", "command.interfaceSizeUp", |s| step(s, true)),
        ("interface-smaller", "command.interfaceSizeDown", |s| step(s, false)),
        ("interface-reset", "command.interfaceSizeReset", |_| 100),
    ];
    for (id, label, to) in sizes {
        register(cx, id, Label::Command(label), Group::View, move |w, cx| {
            set_size(to(size()), w, cx);
            cx.refresh_windows();
        });
    }
    let keys = [
        (crate::primary!("="), "interface-larger"),
        (crate::primary!("+"), "interface-larger"),
        (crate::primary!("shift-="), "interface-larger"),
        (crate::primary!("shift-+"), "interface-larger"),
        (crate::primary!("-"), "interface-smaller"),
        (crate::primary!("0"), "interface-reset"),
    ];
    let pred = commands::workspace_predicate();
    cx.bind_keys(keys.map(|(k, id)| KeyBinding::new(k, Run::new(id), Some(pred))));
}
