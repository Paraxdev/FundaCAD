//! The Move card's resize rows: the factors the cubes write into the scale just before the move, as FundaCAD 1's
//! move card shows its Scale field, one row per axis beside Move X, Y and Z.

use gpui::{App, Context, Focusable as _, Window};

use super::Shell;
use crate::document::Target;
use crate::inspector::{Kind, NumRow, Row, Rule};
use crate::viewport::Typed;

const KEYS: [&str; 3] = ["scale.sx", "scale.sy", "scale.sz"];
/// The popup's MOVE, ANGLE and SCALE, values of the gizmo rather than fields of the move.
pub const TYPED: [&str; 3] = ["gizmo.move", "gizmo.turn", "gizmo.size"];
const TYPED_LABELS: [&str; 3] = ["tool.move", "field.angle", "tool.scale"];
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

/// The popup's rows for MOVE, ANGLE and SCALE, the last left out of a copy, which takes no resize.
pub fn typed_rows(id: &str, values: [f64; 3], sizes: bool) -> Vec<Row> {
    let kinds = [Kind::Length, Kind::Angle, Kind::Count];
    (0..if sizes { 3 } else { 2 })
        .map(|k| {
            Row::Number(NumRow {
                field: TYPED[k].into(),
                label: crate::i18n::t(TYPED_LABELS[k]),
                kind: kinds[k],
                rule: Rule { positive: k == 2, ..Rule::default() },
                value: Some(values[k]),
                expr: None,
                target: Some(Target::Field { feature: id.into(), key: TYPED[k].into() }),
            })
        })
        .collect()
}

/// Which popup value a row's target stands for.
pub fn typed_of(target: &Target) -> Option<Typed> {
    let Target::Field { key, .. } = target else { return None };
    [Typed::Move, Typed::Turn, Typed::Size].into_iter().zip(TYPED).find_map(|(t, k)| (k == key).then_some(t))
}

/// The axis a resize row's target stands for.
pub fn axis_of(target: &Target) -> Option<usize> {
    let Target::Field { key, .. } = target else { return None };
    KEYS.iter().position(|k| k == key)
}

/// Each row's field key and text as the inspector shows it.
pub fn texts(id: &str, factors: [f64; 3]) -> Vec<(String, String)> {
    let mark = crate::i18n::decimal_mark();
    (0..3)
        .map(|k| {
            let key = Target::Field { feature: id.into(), key: KEYS[k].into() }.key();
            (key, crate::i18n::show_stored(&super::history::format_value(factors[k]), mark))
        })
        .collect()
}

impl Shell {
    /// After a drag is let go MOVE and ANGLE count from 0 again on the same document, which a sync passes over.
    pub(super) fn sync_move_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        let (based, ticks) = (v.move_based(), v.move_ticks() + v.freeform_ticks());
        if based == self.based && ticks == self.move_ticks {
            return;
        }
        self.based = based;
        self.move_ticks = ticks;
        for (key, text) in self.factor_texts(cx) {
            let Some(field) = self.fields.get(&key) else { continue };
            if field.input.read(cx).value() != text {
                // As DimInput.updateFromCursor, selected so typing replaces what the drag left.
                let live = field.input.focus_handle(cx).is_focused(window);
                field.input.update(cx, |i, cx| {
                    i.set_value(text, window, cx);
                    if live {
                        i.select_all(window, cx);
                    }
                });
            }
        }
    }

    /// The factor rows' texts, which the History steps do not list, so a sync keeps their fields rather than
    /// dropping them as stale under the focus on every edit.
    pub(super) fn factor_texts(&self, cx: &App) -> Vec<(String, String)> {
        let v = self.viewport.read(cx);
        let Some(id) = self.tool_feature(cx) else { return Vec::new() };
        if v.freeform_step().is_some() {
            return self.number_row_texts(cx);
        }
        let mut out = v.move_factors().map(|s| texts(&id, s)).unwrap_or_default();
        if let Some(t) = v.move_typed() {
            let mark = crate::i18n::decimal_mark();
            let sizes = v.move_factors().is_some();
            out.extend(TYPED.iter().zip(t).take(if sizes { 3 } else { 2 }).map(|(key, x)| {
                let key = Target::Field { feature: id.clone(), key: (*key).into() }.key();
                (key, crate::i18n::show_stored(&super::history::format_value(x), mark))
            }));
        }
        out
    }

    /// The running tool's rows: the feature's own, Offset Face's distance as its total, a full round's distance as
    /// its diameter, then a body move's resize factors.
    pub(super) fn tool_rows(&self, doc: &serde_json::Map<String, serde_json::Value>, id: &str, cx: &App) -> Vec<Row> {
        let v = self.viewport.read(cx);
        if let Some(f) = v.freeform_view().filter(|f| f.id == id) {
            return super::freeform_panel::rows(&f);
        }
        let mut out = crate::inspector::rows(doc, id, v.feature_issues());
        let told =
            |why: &String| out.iter().any(|r| matches!(r, Row::Note { text, warning } if !warning || text == why));
        let refused = v.running().filter(|r| r.feature == id).and_then(|_| v.tool_refusal()).filter(|why| !told(why));
        if let Some(text) = refused {
            out.insert(0, Row::Note { text, warning: false });
        }
        if crate::tools::feature(doc, id).is_some_and(crate::tools::sketch_move::carries) {
            out.retain(|r| !matches!(r, Row::Toggle { field: "copy", .. } | Row::Target { .. }));
        }
        if let Some(s) = v.move_factors() {
            out.extend(rows(id, s));
        }
        if let Some(t) = v.move_typed() {
            out.extend(typed_rows(id, t, v.move_factors().is_some()));
        }
        super::offset_total::rows(&mut out, id, v.offset_thickness());
        super::radial_size::rows(&mut out, id, v.radial_size());
        if v.round_push() {
            super::radial_size::resizing(&mut out);
        }
        super::hole_offset::rows(&mut out, id, v.hole_offset());
        super::text_fonts::rows(&mut out, v.fonts());
        out
    }
}

#[cfg(test)]
#[path = "move_scale_tests.rs"]
mod tests;
