//! How much the app tells a screen reader, FundaCAD 1's announcement verbosity.

pub const KEY: &str = "a11y.announcements";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Off,
    Errors,
    /// Prompts and results as well.
    #[default]
    Normal,
    /// Every change.
    Verbose,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Off, Level::Errors, Level::Normal, Level::Verbose];

    pub fn id(self) -> &'static str {
        match self {
            Level::Off => "off",
            Level::Errors => "errors",
            Level::Normal => "normal",
            Level::Verbose => "verbose",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Off => "prefs.verbosity.off",
            Level::Errors => "prefs.verbosity.errors",
            Level::Normal => "prefs.verbosity.normal",
            Level::Verbose => "prefs.verbosity.verbose",
        }
    }
}

pub fn current() -> Level {
    let id = crate::settings::read::<String>(KEY).unwrap_or_default();
    Level::ALL.into_iter().find(|l| l.id() == id).unwrap_or_default()
}
