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
    /// Set for a form a package describes in `ui/<type>.json`, which answers in place of the functions above.
    pub form: Option<&'static super::forms::Form>,
}

impl FeatureKind {
    pub fn applies(&self, field: &str, v: &Map<String, Value>) -> bool {
        self.form.map_or_else(|| (self.applies)(field, v), |f| f.applies(field, v))
    }

    pub fn label(&self, field: &str, v: &Map<String, Value>) -> Option<&'static str> {
        self.form.map_or_else(|| (self.label)(field, v), |f| f.label(field, v))
    }

    pub fn placed(&self, f: &mut Map<String, Value>, field: &str, value: &Value) -> Result<(), &'static str> {
        match self.form {
            Some(form) => form.placed(f, field, value),
            None => (self.placed)(f, field, value),
        }
    }

    pub fn absent(&self, field: &str) -> Option<f64> {
        self.form.map_or_else(|| (self.absent)(field), |f| f.absent(field))
    }

    pub fn rule(&self, field: &str) -> Rule {
        self.form.map_or_else(|| (self.rule)(field), |f| f.rule(field))
    }

    pub fn more(&self, v: &Map<String, Value>) -> Vec<(String, String, Kind)> {
        self.form.map_or_else(|| (self.more)(v), |f| f.more(v))
    }

    /// What OK waits for, in the reader's language.
    pub fn short(&self, v: &Map<String, Value>) -> Option<String> {
        self.form.map_or_else(|| (self.short)(v).map(crate::i18n::t), |f| f.short(v))
    }
}

const KINDS: &[&FeatureKind] = &[&super::organic::KIND];

/// The compiled in kinds, then the forms packages describe.
pub fn kind(ty: &str) -> Option<&'static FeatureKind> {
    native(ty).or_else(|| super::forms::kind(ty))
}

pub fn native(ty: &str) -> Option<&'static FeatureKind> {
    KINDS.iter().copied().find(|k| k.ty == ty)
}
