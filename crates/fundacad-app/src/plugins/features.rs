//! What a plugin tells the app about a feature type of its own, FundaCAD 1's `features` contribution: its rows, its
//! targets, which rows apply, and its name and icon. Read whether or not the plugin runs, so a document keeps showing
//! its values in the plugin's words.

use serde_json::{Map, Value};

use crate::inspector::{ChoiceField, Kind, Rule, TargetField, ToggleField};

/// A row that holds a file path, chosen with the system's file dialog.
pub struct FileField {
    pub field: &'static str,
    pub label: &'static str,
    /// The key of the filter's name and the extensions it lets through.
    pub filter: (&'static str, &'static [&'static str]),
}

pub struct FeatureKind {
    pub ty: &'static str,
    pub glyph: &'static str,
    /// The key of its name.
    pub name: &'static str,
    pub nums: &'static [(&'static str, &'static str, Kind)],
    /// Rows past `nums` that the feature's own values name, as (path, spoken label, kind).
    pub more: fn(&Map<String, Value>) -> Vec<(String, String, Kind)>,
    pub choices: &'static [ChoiceField],
    pub toggles: &'static [ToggleField],
    pub files: &'static [FileField],
    pub targets: &'static [TargetField],
    pub applies: fn(&str, &Map<String, Value>) -> bool,
    /// The key of a row's label when it changes with another field.
    pub label: fn(&str, &Map<String, Value>) -> Option<&'static str>,
    /// Called with a picked entry before it lands in `field`, to fill what goes with it or refuse it.
    pub placed: fn(&mut Map<String, Value>, &str, &Value) -> Result<(), &'static str>,
    /// The value a number means while the feature leaves it out, the builder's default.
    pub absent: fn(&str) -> Option<f64>,
    pub rule: fn(&str) -> Rule,
    /// The key of why OK must wait, when the feature still lacks what it is built on.
    pub short: fn(&Map<String, Value>) -> Option<&'static str>,
}

const KINDS: &[&FeatureKind] = &[&super::texture::KIND, &super::organic::KIND];

pub fn kind(ty: &str) -> Option<&'static FeatureKind> {
    KINDS.iter().copied().chain(&super::toolbox::KINDS).find(|k| k.ty == ty)
}
