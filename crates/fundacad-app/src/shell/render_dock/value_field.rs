//! The value field shared by the node editor's rows and the Material tab's rows: the number shown in a kit field, a
//! click turns it into a typed entry that takes `0.5`, `.5`, `50%` or `50 %` and clamps to the field's range.

#[cfg(test)]
#[path = "value_field_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::CONTROL_R;
use crate::i18n::t as t_;
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{Theme, R_MARK, S_2};
use crate::ui::look::{Look, Status};
use crate::ui::tokens::{Fc1Colors as _, FS_11};
use crate::ui::{field, tooltip};

/// A row's value field width: room for `0.00` and `50.00` at the field's text size.
pub const W: f32 = 44.0;
/// The panel's field height, the node's rows pass their own.
pub const H: f32 = 20.0;
const CARET_W: f32 = 1.0;

/// What `text` sets on a field from `lo` to `hi`: a plain or fractional number, or a percent of one.
pub fn parse_amount(text: &str, lo: f32, hi: f32) -> Option<f32> {
    let s = text.trim().replace(',', ".");
    let (num, percent) = match s.strip_suffix('%') {
        Some(rest) => (rest.trim_end(), true),
        None => (s.as_str(), false),
    };
    let v: f32 = num.parse().ok().filter(|v: &f32| v.is_finite())?;
    Some((if percent { v / 100.0 } else { v }).clamp(lo, hi))
}

/// Whether a range reads as a fraction, drawn as a slider with its field.
pub fn is_fraction(lo: f32, hi: f32) -> bool {
    lo == 0.0 && hi == 1.0
}

/// The field being typed into. `fresh` while the value shown is still selected, so the first key replaces it.
#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub text: String,
    pub fresh: bool,
    pub lo: f32,
    pub hi: f32,
    commit: Rc<dyn Fn(f32, &mut App)>,
    /// Whether Tab, once it set the value, goes on to the next stop.
    onward: bool,
    /// Whether the field was drawn since the last [`sweep`], true at first so the frame that begins it counts.
    drawn: Cell<bool>,
}

impl Entry {
    pub fn new(id: impl Into<String>, shown: String, (lo, hi): (f32, f32), commit: Rc<dyn Fn(f32, &mut App)>) -> Self {
        Entry { id: id.into(), text: shown, fresh: true, lo, hi, commit, onward: false, drawn: Cell::new(true) }
    }

    pub fn tab_goes_on(mut self) -> Self {
        self.onward = true;
        self
    }

    pub fn put(&mut self, s: &str) {
        if std::mem::take(&mut self.fresh) {
            self.text.clear();
        }
        self.text.push_str(s);
    }

    pub fn back(&mut self) {
        if std::mem::take(&mut self.fresh) {
            self.text.clear();
        } else {
            self.text.pop();
        }
    }

    pub fn value(&self) -> Option<f32> {
        parse_amount(&self.text, self.lo, self.hi)
    }
}

#[derive(Default)]
pub struct Typing(pub Option<Entry>);

impl Global for Typing {}

pub fn begin(entry: Entry, cx: &mut App) {
    commit(cx);
    cx.default_global::<Typing>().0 = Some(entry);
    cx.refresh_windows();
}

pub fn active(cx: &App) -> Option<&Entry> {
    cx.try_global::<Typing>().and_then(|t| t.0.as_ref())
}

pub fn is_active(cx: &App, id: &str) -> bool {
    active(cx).is_some_and(|e| e.id == id)
}

/// Sets what was typed and ends the entry. What it opened with is rounded, or stands for several values, so that sets
/// nothing. Text that is no number leaves the value as it was and says so.
pub fn commit(cx: &mut App) {
    let Some(e) = cx.has_global::<Typing>().then(|| cx.global_mut::<Typing>().0.take()).flatten() else { return };
    if e.fresh {
        return cx.refresh_windows();
    }
    if let Some(v) = e.value() {
        (e.commit)(v, cx);
    } else if !e.text.trim().is_empty() {
        crate::overlay::toast(cx, crate::overlay::Toast::error(t_("ui.number.notNumber")));
    }
    cx.refresh_windows();
}

/// Drops the entry when its field was not drawn in the frame before. Note: a field can vanish without a press
/// (an undo removes its node, a script edit, a shortcut that closes its panel), and the open entry would then keep
/// every plain key from the app.
pub fn sweep(cx: &mut App) {
    if cx.try_global::<Typing>().is_some_and(|t| stale(&t.0)) {
        cancel(cx);
    }
}

/// Whether `entry` was not drawn since the last call, and clears its mark for the frame to come.
pub fn stale(entry: &Option<Entry>) -> bool {
    entry.as_ref().is_some_and(|e| !e.drawn.replace(false))
}

/// Ends the entry without setting it when it is one of the fields whose id starts with `prefix`.
pub fn cancel_under(prefix: &str, cx: &mut App) {
    if active(cx).is_some_and(|e| e.id.starts_with(prefix)) {
        cancel(cx);
    }
}

pub fn cancel(cx: &mut App) {
    if cx.has_global::<Typing>() {
        cx.global_mut::<Typing>().0 = None;
    }
    cx.refresh_windows();
}

/// The keys of the open entry, true when used. Every key goes to it but shortcuts with Ctrl or the platform key.
pub fn key(ks: &Keystroke, cx: &mut App) -> bool {
    if active(cx).is_none() {
        return false;
    }
    let m = &ks.modifiers;
    if m.control || m.platform {
        return false;
    }
    let onward = active(cx).is_some_and(|e| e.onward);
    match ks.key.as_str() {
        "tab" if onward => {
            commit(cx);
            return false;
        }
        "enter" | "tab" => commit(cx),
        "escape" => cancel(cx),
        "backspace" => edit_entry(cx, Entry::back),
        _ => {
            if let Some(c) = ks.key_char.clone().filter(|c| !m.alt && c.chars().all(|c| !c.is_control())) {
                edit_entry(cx, |e| {
                    if crate::shell::numpad::replacing() {
                        e.fresh = true;
                    }
                    e.put(&c)
                });
            }
        }
    }
    true
}

fn edit_entry(cx: &mut App, f: impl FnOnce(&mut Entry)) {
    if let Some(e) = cx.default_global::<Typing>().0.as_mut() {
        f(e);
    }
    cx.refresh_windows();
}

/// The field's look, the inspector's number field at a row's size, lit while typed into.
pub fn look(t: &Theme, hover: bool, typing: bool) -> Look {
    let s = if typing {
        Status::FOCUS
    } else if hover {
        Status::HOVER
    } else {
        Status::REST
    };
    let mut l = field::look(t, field::Kind::Param, field::Check::Fine, s);
    l.radius = CONTROL_R;
    l.squircle = true;
    l.text = FS_11;
    l
}

/// The field at zoom `z`, `w` by `h` before zoom, showing `shown` or the text typed into it.
pub fn field(t: &Theme, z: f32, id: &str, shown: String, (w, h): (f32, f32), cx: &App) -> Transition<Stateful<Div>> {
    let typing = active(cx).filter(|e| e.id == id).cloned();
    if let Some(e) = active(cx).filter(|e| e.id == id) {
        e.drawn.set(true);
    }
    let l = look(t, false, typing.is_some());
    let wash = match typing {
        Some(_) => Wash::default(),
        None => Wash::bg(look(t, true, false).bg),
    };
    let el = hover_wash(
        SharedString::from(format!("{id}-wash")),
        div().id(SharedString::from(id.to_string())).capture_any_mouse_down({
            let value = shown.clone();
            move |ev, w, cx| {
                if ev.button == MouseButton::Left {
                    crate::shell::numpad::keyed(&value, "", ev.position, w, cx)
                }
            }
        }),
        wash,
    )
    .flex_none()
    .w(px(w * z))
    .h(px(h * z))
    .px(px(S_2 * z / 2.0))
    .flex()
    .items_center()
    .justify_end()
    .overflow_hidden()
    .whitespace_nowrap()
    .cursor_text()
    .bg(l.bg)
    .text_color(l.fg)
    .text_size(px((l.text * z).max(5.0)))
    .rounded(px(l.radius * z))
    .squircle()
    .border(px(l.edge_w))
    .border_color(l.edge)
    .shadow(l.shadow.clone());
    match typing {
        Some(e) => {
            let text = div()
                .when(e.fresh, |d| d.bg(t.accent_mix(0.3)).rounded(px(R_MARK * z)).squircle())
                .child(e.text.clone());
            el.child(text)
                .child(div().flex_none().w(px(CARET_W)).h(px(l.text * z)).bg(t.accent))
                .on_mouse_down_out(|_, _, cx| commit(cx))
        }
        None => el.tooltip(tooltip::text(t_("render.value.tip"))).child(shown),
    }
}
