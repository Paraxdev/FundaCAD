//! The welcome block a fresh user sees, the What's new card after an update, and the "Show Home on startup" switch.

pub const STARTUP_KEY: &str = "welcomeOnStartup";
pub const CLOSED_KEY: &str = "welcomeClosed";
pub const SEEN_KEY: &str = "whatsNewSeen";
pub const VERSION: &str = env!("FUNDACAD_VERSION");
pub const RELEASES_URL: &str = "https://github.com/Paraxdev/fundacad/releases";

/// A group of the What's new card: its title's key and its bullets' keys.
pub struct NotesGroup {
    pub title: &'static str,
    pub bullets: &'static [&'static str],
}

/// What changed in this version, as lines of the catalog. Update it with each release.
pub const NOTES: &[NotesGroup] = &[
    NotesGroup {
        title: "home.news.app.title",
        bullets: &["home.news.app.native", "home.news.app.home", "home.news.app.languages"],
    },
    NotesGroup { title: "home.news.files.title", bullets: &["home.news.files.same", "home.news.files.recover"] },
];

pub fn on_startup() -> bool {
    crate::settings::read(STARTUP_KEY).unwrap_or(true)
}

pub fn set_on_startup(on: bool) {
    crate::settings::write(STARTUP_KEY, &on);
}

pub fn closed() -> bool {
    crate::settings::read(CLOSED_KEY).unwrap_or(false)
}

pub fn close() {
    crate::settings::write(CLOSED_KEY, &true);
}

/// Home shows at launch when no file was asked for and the person has not turned it off.
pub fn shows_at_launch(opens_file: bool, on_startup: bool) -> bool {
    !opens_file && on_startup
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Show,
    /// A brand new install has nothing to compare with, so it only notes this version as seen.
    Record,
    Nothing,
}

/// The notes change with the release, not with each 2.0.0-indev.<run> build, so the card keys on 2.0.0.
pub fn notes_version(version: &str) -> &str {
    version.split(['-', '+']).next().unwrap_or(version)
}

pub fn decide(returning: bool, seen: Option<&str>, version: &str, has_notes: bool) -> News {
    if !has_notes || seen.map(notes_version) == Some(notes_version(version)) {
        News::Nothing
    } else if returning {
        News::Show
    } else {
        News::Record
    }
}

pub fn seen() -> Option<String> {
    crate::settings::read(SEEN_KEY)
}

pub fn mark_seen() {
    crate::settings::write(SEEN_KEY, &notes_version(VERSION));
}

/// The card's title, with the version when it reads as one.
pub fn news_title(version: &str) -> String {
    if version.starts_with(|c: char| c.is_ascii_digit()) {
        crate::i18n::tr!("home.news.titleVersion", version = version.to_string())
    } else {
        crate::i18n::t("home.news.title")
    }
}
