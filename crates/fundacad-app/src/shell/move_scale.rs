//! The Move card's resize rows: the factors the cubes write into the scale just before the move, as FundaCAD 1's
//! move card shows its Scale field, one row per axis beside Move X, Y and Z.

use gpui::App;

use super::Shell;
use crate::document::Target;
use crate::inspector::{Kind, NumRow, Row, Rule};

const KEYS: [&str; 3] = ["scale.sx", "scale.sy", "scale.sz"];
const LABELS: [&str; 3] = ["field.xFactor", "field.yFactor", "field.zFactor"];

/// The rows for `factors`, pointing at the move `id` under keys the inspector's own fields never use.
pub fn rows(id: &str, factors: [f64; 3]) -> Vec<Row> {
    (0..3)
        .map(|k| {
            Row::Number(NumRow {
                field: KEYS[k].into(),
                label: crate::i18n::t(LABELS[k]),
                kind: Kind::Count,
                rule: Rule { positive: true, ..Rule::default() },
                value: Some(factors[k]),
                expr: None,
                target: Some(Target::Field { feature: id.into(), key: KEYS[k].into() }),
            })
        })
        .collect()
}

/// The axis a resize row's target stands for.
pub fn axis_of(target: &Target) -> Option<usize> {
    let Target::Field { key, .. } = target else { return None };
    KEYS.iter().position(|k| k == key)
}

impl Shell {
    /// The running tool's rows: the feature's own, then a body move's resize factors.
    pub(super) fn tool_rows(&self, doc: &serde_json::Map<String, serde_json::Value>, id: &str, cx: &App) -> Vec<Row> {
        let v = self.viewport.read(cx);
        let mut out = crate::inspector::rows(doc, id, v.feature_issues());
        if let Some(s) = v.move_factors() {
            out.extend(rows(id, s));
        }
        out
    }
}

#[cfg(test)]
#[path = "move_scale_tests.rs"]
mod tests;
