//! How large what is written over the model is drawn, FundaCAD 1's viewportLabels.ts: the sketch dimensions, marks and
//! plane names, the readings on the model and the view cube.

#[cfg(test)]
#[path = "label_size_tests.rs"]
mod tests;

use gpui::{px, Pixels};

use crate::theme::FS_MICRO;

pub const KEY: &str = "a11y.viewportLabels";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelSize {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl LabelSize {
    pub const ALL: [LabelSize; 4] = [LabelSize::Small, LabelSize::Medium, LabelSize::Large, LabelSize::ExtraLarge];

    pub fn id(self) -> &'static str {
        match self {
            LabelSize::Small => "s",
            LabelSize::Medium => "m",
            LabelSize::Large => "l",
            LabelSize::ExtraLarge => "xl",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LabelSize::Small => "prefs.viewportLabels.small",
            LabelSize::Medium => "prefs.viewportLabels.medium",
            LabelSize::Large => "prefs.viewportLabels.large",
            LabelSize::ExtraLarge => "prefs.viewportLabels.extraLarge",
        }
    }

    pub fn scale(self) -> f32 {
        match self {
            LabelSize::Small => 0.85,
            LabelSize::Medium => 1.,
            LabelSize::Large => 1.25,
            LabelSize::ExtraLarge => 1.5,
        }
    }
}

pub fn current() -> LabelSize {
    let id = crate::settings::read::<String>(KEY).unwrap_or_default();
    LabelSize::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
}

pub fn scale() -> f32 {
    current().scale()
}

/// The size of a label drawn `size` high at Medium, never under the smallest text the app shows.
pub fn font(size: f32) -> Pixels {
    px((size * scale()).max(FS_MICRO))
}
