//! Offset Face's Total, faceOffsetTool.ts totalToggle: while on, the popup's D reads and takes the whole thickness to
//! the opposite face instead of the change. It lasts the session and is never saved to the feature.

#[cfg(test)]
#[path = "offset_total_tests.rs"]
mod tests;

use std::cell::Cell;

use gpui::App;

use super::Shell;
use crate::document::Target;
use crate::inspector::Row;

/// The field key of the total row, which the feature itself never has.
const KEY: &str = "offset.total";

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

pub fn on() -> bool {
    ON.get()
}

pub fn toggle() {
    ON.set(!ON.get());
}

/// The feature's distance row as the total row when Total is on and the face has a thickness behind it.
pub fn rows(rows: &mut [Row], id: &str, thickness: Option<f64>) {
    let Some(base) = thickness.filter(|_| on()) else { return };
    for row in rows {
        let Row::Number(n) = row else { continue };
        if n.field != "distance" || n.expr.is_some() || n.target.is_none() {
            continue;
        }
        n.value = n.value.map(|d| base + d);
        n.target = Some(Target::Field { feature: id.into(), key: KEY.into() });
    }
}

/// The feature field a typed total sets and the change it asks for, as fromField.
pub fn untotal(target: Target, typed: f64, thickness: Option<f64>) -> (Target, f64) {
    match (target, thickness) {
        (Target::Field { feature, key }, Some(base)) if key == KEY => {
            (Target::Field { feature, key: "distance".into() }, ((typed - base) * 1e6).round() / 1e6)
        }
        (target, _) => (target, typed),
    }
}

impl Shell {
    pub(super) fn offset_thickness(&self, cx: &App) -> Option<f64> {
        self.viewport.read(cx).offset_thickness()
    }

    /// The total row's text, so a sync keeps its field and shows the thickness the last edit left.
    pub(super) fn total_texts(&self, cx: &App) -> Vec<(String, String)> {
        self.tool_row_text(KEY, cx)
    }

    /// The running tool's row at the shell only field `field`, as the text a sync gives its input.
    pub(super) fn tool_row_text(&self, field: &str, cx: &App) -> Vec<(String, String)> {
        let (Some(id), Some(doc)) = (self.tool_feature(cx), self.source.as_ref()) else { return Vec::new() };
        let key = Target::Field { feature: id.clone(), key: field.into() }.key();
        self.tool_rows(doc, &id, cx)
            .into_iter()
            .find_map(|r| match r {
                Row::Number(n) if n.target.as_ref().is_some_and(|t| t.key() == key) => n.value,
                _ => None,
            })
            .map(|v| {
                let text = crate::i18n::show_stored(&super::history::format_value(v), crate::i18n::decimal_mark());
                vec![(key, text)]
            })
            .unwrap_or_default()
    }
}

#[cfg(feature = "shot")]
/// A shot run's `offset-total` step presses the chip, the shot steps have no click.
pub fn install_shot(cx: &mut App) {
    crate::commands::register(
        cx,
        "offset-total",
        crate::i18n::Label::Key("field.total"),
        crate::commands::Group::View,
        |w, _| {
            toggle();
            w.refresh();
        },
    );
}
