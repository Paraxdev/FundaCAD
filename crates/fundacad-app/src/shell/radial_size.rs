//! Press/Pull on a full round face: the distance row reads and takes the round's diameter, a typed diameter goes
//! back to the feature as the distance that makes it.

#[cfg(test)]
#[path = "radial_size_tests.rs"]
mod tests;

use gpui::App;

use super::Shell;
use crate::document::Target;
use crate::inspector::{NumRow, Row};
use crate::viewport::RoundSize;

/// The field key of the diameter row, which the feature itself never has.
const KEY: &str = "radial.diameter";

pub fn rows(rows: &mut [Row], id: &str, size: Option<RoundSize>) {
    let Some(s) = size.filter(|s| s.full) else { return };
    for row in rows {
        let Row::Number(n) = row else { continue };
        if n.field != "distance" || n.expr.is_some() || n.target.is_none() {
            continue;
        }
        n.label = crate::i18n::t("field.diameter");
        n.rule.positive = true;
        n.value = n.value.map(|d| 2.0 * (s.base + if s.solid_inside { d } else { -d }));
        n.target = Some(Target::Field { feature: id.into(), key: KEY.into() });
    }
}

/// Drops what a round's resize has no use for: a taper or a mode of its own would end it.
pub fn resizing(rows: &mut Vec<Row>) {
    rows.retain(|r| match r {
        Row::Number(n) => n.field != "taper",
        Row::Choice(c) => c.field != "mode",
        _ => true,
    });
}

/// What the row is called where a tool names its fields itself.
pub fn label(row: &NumRow) -> Option<&str> {
    let ours = matches!(&row.target, Some(Target::Field { key, .. }) if key == KEY);
    ours.then_some(row.label.as_str())
}

pub fn unsize(target: Target, typed: f64, size: Option<RoundSize>) -> (Target, f64) {
    match (target, size) {
        (Target::Field { feature, key }, Some(s)) if key == KEY => {
            let delta = typed / 2.0 - s.base;
            let distance = if s.solid_inside { delta } else { -delta };
            (Target::Field { feature, key: "distance".into() }, (distance * 1e6).round() / 1e6)
        }
        (target, _) => (target, typed),
    }
}

impl Shell {
    pub(super) fn radial_size(&self, cx: &App) -> Option<RoundSize> {
        self.viewport.read(cx).radial_size()
    }

    /// The diameter row's text, so a sync keeps its field and shows the diameter the last edit left.
    pub(super) fn radial_texts(&self, cx: &App) -> Vec<(String, String)> {
        self.tool_row_text(KEY, cx)
    }
}
