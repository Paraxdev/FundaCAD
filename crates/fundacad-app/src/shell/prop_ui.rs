//! Props in the shell: the Insert commands, which open Render first, and the selected prop's card.

#[cfg(test)]
#[path = "prop_ui_tests.rs"]
mod tests;

use gpui::*;

use super::light_ui::card_row;
use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{t as tx, tr, Label};
use crate::overlay::{toast, Toast};
use crate::theme::{Theme, FS_SMALL, S_1};
use crate::ui::text;
use crate::viewport::props::{self, Preset, Prop, FARTHEST, SIZE_MIN};
use crate::viewport::studio::Workspace;
use crate::viewport::Viewport;

const INSERT: [(&str, Preset); 5] = [
    ("insert-prop-shelf", Preset::Shelf),
    ("insert-prop-backdrop", Preset::Backdrop),
    ("insert-prop-box", Preset::Box),
    ("insert-prop-cylinder", Preset::Cylinder),
    ("insert-prop-sphere", Preset::Sphere),
];

const ROWS: [(&str, &str, &str); 3] =
    [("position", "field.position", "mm"), ("turn", "render.rotation", "°"), ("size", "field.size", "mm")];
const AXES: [&str; 3] = ["X", "Y", "Z"];

/// A typed place in mm or an angle, or why it is not one.
pub(super) fn coordinate(typed: &str) -> Result<f64, String> {
    let n = super::history::format_value;
    match crate::document::parse_value(typed) {
        None => Err(tr!("sketch.point.notNumberText", text = typed.trim())),
        Some(v) if v.abs() > FARTHEST => Err(tr!("prop.error.far", max = n(FARTHEST))),
        Some(v) => Ok(v),
    }
}

pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    for (id, preset) in INSERT {
        let v = viewport.downgrade();
        register(cx, id, Label::Key(preset.label_key()), Group::Tools, move |_, cx| {
            let Some(v) = v.upgrade() else { return };
            if super::render_dock::enter(&v, Workspace::Render, cx) {
                v.update(cx, |v, cx| v.insert_prop(preset, cx));
            }
        });
    }
}

fn field_key(id: &str, what: &str, axis: usize) -> String {
    format!("pr:{id}:{what}{axis}")
}

/// The value a field stands for, by its name such as `size2`.
fn value_of<'a>(p: &'a mut Prop, what: &str) -> Option<&'a mut f64> {
    let (row, axis) = what.split_at_checked(what.len().checked_sub(1)?)?;
    let all = match row {
        "position" => &mut p.position,
        "turn" => &mut p.turn,
        "size" => &mut p.size,
        _ => return None,
    };
    match axis {
        "0" => Some(&mut all.x),
        "1" => Some(&mut all.y),
        "2" => Some(&mut all.z),
        _ => None,
    }
}

fn text_of(p: &Prop, what: &str) -> String {
    value_of(&mut p.clone(), what).map_or(String::new(), |v| super::history::format_value(*v))
}

/// `p` with `what` set from typed text, or why it is not a usable value.
fn apply(p: &Prop, what: &str, typed: &str) -> Result<Prop, String> {
    let v = coordinate(typed)?;
    let n = super::history::format_value;
    if what.starts_with("size") && v < SIZE_MIN {
        return Err(tr!("prop.error.size", min = n(SIZE_MIN), max = n(FARTHEST)));
    }
    let mut next = p.clone();
    if let Some(at) = value_of(&mut next, what) {
        *at = v;
    }
    Ok(next)
}

impl Shell {
    fn selected_prop(&self, cx: &App) -> Option<Prop> {
        let v = self.viewport.read(cx);
        props::find(v.doc(), v.selected_prop()?)
    }

    pub(super) fn ensure_prop_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut texts: Vec<(String, String)> = Vec::new();
        if let Some(p) = self.selected_prop(cx) {
            for (what, ..) in ROWS {
                texts.extend((0..3).map(|k| (field_key(&p.id, what, k), text_of(&p, &format!("{what}{k}")))));
            }
        }
        self.keep_card_fields("pr:", &texts, window, cx);
    }

    /// Makes the fields of a card, whose keys all begin with `prefix`, and drops the ones it no longer shows.
    pub(super) fn keep_card_fields(
        &mut self,
        prefix: &str,
        texts: &[(String, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (key, shown) in texts {
            let input = self.field(key, shown, window, cx);
            // A drag or an undo changes the value under its field.
            if !input.focus_handle(cx).is_focused(window) && input.read(cx).value() != shown.as_str() {
                input.update(cx, |i, cx| i.set_value(shown.clone(), window, cx));
            }
        }
        self.fields.retain(|k, _| !k.starts_with(prefix) || texts.iter().any(|(t, _)| t == k));
    }

    /// The two rows of a card's X, Y and Z boxes, `key` naming the field of each axis.
    pub(super) fn xyz_rows(&self, t: &Theme, label: String, unit: &str, key: impl Fn(usize) -> String) -> [Div; 2] {
        let boxes = (0..3).map(|k| self.card_box(t, &key(k), unit, AXES[k]));
        let mark = text(t, FS_SMALL).text_color(t.text_mute).child(unit.to_string());
        [card_row(t, label).justify_between().child(mark), div().flex().gap(px(S_1)).children(boxes)]
    }

    /// Applies a typed value of the selected prop, true when `key` is a prop's field.
    pub(super) fn prop_commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((id, what)) = key.strip_prefix("pr:").and_then(|rest| rest.rsplit_once(':')) else { return false };
        let Some(p) = props::find(self.viewport.read(cx).doc(), id) else { return true };
        let Some(input) = self.fields.get(key).map(|f| f.input.clone()) else { return true };
        let typed = input.read(cx).value().to_string();
        if text_of(&p, what) != typed.trim() {
            match apply(&p, what, &typed) {
                Ok(next) => self.viewport.update(cx, |v, cx| v.edit_prop(None, next, tx("prop.edit"), cx)),
                Err(why) => toast(cx, Toast::warning(why)),
            }
        }
        let shown = props::find(self.viewport.read(cx).doc(), id).map_or(String::new(), |p| text_of(&p, what));
        input.update(cx, |i, cx| i.set_value(shown, window, cx));
        true
    }

    pub(super) fn prop_card(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.selected_prop(cx)?;
        let close = |v: &mut Viewport, cx: &mut Context<Viewport>| v.select_prop(None, cx);
        let mut card = self.stage_card(t, "prop-card", p.label(), close, cx);
        for (what, label, unit) in ROWS {
            card = card.children(self.xyz_rows(t, tx(label), unit, |k| field_key(&p.id, what, k)));
        }
        Some(crate::motion::glass_in("prop-card-in", card).into_any_element())
    }
}
