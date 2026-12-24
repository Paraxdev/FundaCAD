//! The Hole card's X and Y of the first hole from the face centre, and the button that centres it, FundaCAD 1's
//! holeTool.ts fields.

use gpui::{Context, Window};

use super::Shell;
use crate::document::Target;
use crate::inspector::{Kind, NumRow, Row, Rule};

/// Row keys the hole feature itself never has.
const KEYS: [&str; 2] = ["hole.x", "hole.y"];

/// Puts the X and Y rows under what the hole `id` is applied to.
pub fn rows(rows: &mut Vec<Row>, id: &str, offset: Option<[f64; 2]>) {
    let Some(offset) = offset else { return };
    let at = rows.iter().rposition(|r| matches!(r, Row::Target { .. })).map_or(0, |i| i + 1);
    let own = (0..2).map(|k| {
        Row::Number(NumRow {
            field: KEYS[k].into(),
            label: ["X", "Y"][k].into(),
            kind: Kind::Length,
            rule: Rule::default(),
            value: Some(offset[k]),
            expr: None,
            target: Some(Target::Field { feature: id.into(), key: KEYS[k].into() }),
        })
    });
    rows.splice(at..at, own);
}

pub fn axis_of(target: &Target) -> Option<usize> {
    let Target::Field { key, .. } = target else { return None };
    KEYS.iter().position(|k| k == key)
}

/// Whether `row` is the last of the offset rows, which the Centre button follows.
pub fn ends(row: &Row) -> bool {
    matches!(row, Row::Number(n) if n.field == KEYS[1])
}

impl Shell {
    pub(super) fn centre_hole(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(why) = self.viewport.update(cx, |v, cx| v.centre_hole(cx)) {
            self.viewport.update(cx, |v, cx| v.say(why, cx));
        }
        self.sync(window, cx);
        // A focused field is left alone by a sync, and would write its old number back when it loses focus.
        let texts: Vec<_> = KEYS.iter().flat_map(|k| self.tool_row_text(k, cx)).collect();
        for (key, text) in texts {
            if let Some(field) = self.fields.get(&key) {
                field.input.update(cx, |i, cx| i.set_value(text, window, cx));
            }
        }
    }
}
