//! The running feature tool's popup in the shell: its fields are the tool's own number rows, so typing commits through
//! the same check and undo step as the History inspector, and its switch sets the same option.

use std::cell::RefCell;

use gpui::*;
use serde_json::Value;

use super::tools::{self as spec, ChipSpec};
use super::{Act, Field, ValuePopup};
use crate::inspector::Row;
use crate::shell::Shell;
use crate::theme::Theme;

thread_local! {
    /// The showing that last took focus, so a popup takes it once and not on every frame.
    static FOCUSED: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

/// The running feature's type when it takes the popup.
pub fn popup_type(f: &Value) -> Option<&str> {
    let ty = f.get("type").and_then(Value::as_str)?;
    spec::spec(ty).map(|_| ty)
}

impl Shell {
    /// The running tool's popup, None while it still waits for what it acts on or takes the docked card.
    pub(in crate::shell) fn tool_popup(&self, cx: &mut Context<Self>) -> Option<ValuePopup> {
        self.popup_parts(cx).map(|(p, _)| p)
    }

    /// The popup and the field keys of its typed values.
    fn popup_parts(&self, cx: &mut Context<Self>) -> Option<(ValuePopup, Vec<String>)> {
        let v = self.viewport.read(cx);
        let run = v.running()?;
        let doc = v.doc()?;
        let f = crate::tools::feature(doc, &run.feature)?.clone();
        let ty = popup_type(&f)?;
        let (fields, chip) = spec::spec(ty)?;
        if run.missing(doc).is_some() {
            return None;
        }
        let id = run.feature.clone();
        let at = v.popup_spot();
        let rows = self.source.as_ref().map(|d| self.tool_rows(d, &id, cx)).unwrap_or_default();
        let mut popup = ValuePopup::new(format!("tool:{id}")).at(at);
        let mut keys = Vec::new();
        for s in fields {
            let Some(n) = rows.iter().find_map(|r| match r {
                Row::Number(n) if n.field == s.field => Some(n),
                _ => None,
            }) else {
                continue;
            };
            let mut field = Field::new(s.label.text(), n.kind.unit()).icon(s.icon);
            let key = n.target.as_ref().filter(|_| n.expr.is_none()).map(|t| t.key());
            match key.and_then(|k| self.fields.get(&k).map(|f| (k, f))) {
                Some((k, input)) => {
                    field = field.input(input.input.clone());
                    keys.push(k);
                }
                None => field = field.text(n.expr.clone().unwrap_or_default()),
            }
            popup = popup.field(field);
        }
        for chip in chip.into_iter().chain(spec::more_chips(ty).iter().copied()) {
            let (label, on) = spec::chip_face(chip, &f);
            let shell = cx.entity().downgrade();
            popup = popup.chip(label, on, move |_, cx| {
                let _ = shell.update(cx, |s, cx| s.popup_chip(chip, cx));
            });
        }
        let problem = keys.iter().find_map(|k| self.inspector_problem(k));
        Some((popup.problem(problem.map(SharedString::from)), keys))
    }

    fn popup_chip(&mut self, chip: ChipSpec, cx: &mut Context<Self>) {
        let Some(id) = self.tool_feature(cx) else { return };
        let Some(f) = self.viewport.read(cx).doc().and_then(|d| crate::tools::feature(d, &id)).cloned() else {
            return;
        };
        let (field, value) = spec::chip_press(chip, &f);
        self.apply_option(id, field, value, cx);
    }

    /// The popup's element, focused on its first field the first frame it shows.
    pub(in crate::shell) fn popup_card(
        &self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(popup) = self.tool_popup(cx) else {
            FOCUSED.with(|f| f.borrow_mut().take());
            return None;
        };
        let fresh = FOCUSED.with(|f| f.borrow_mut().replace(popup.id().clone()).as_ref() != Some(popup.id()));
        if fresh {
            let first = popup.clone();
            window.defer(cx, move |window, cx| first.focus_first(window, cx));
        }
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |window, cx| {
                let _ = ok.update(cx, |s, cx| s.popup_commit(window, cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |s, cx| s.popup_cancel(cx));
            },
        ))
    }

    /// Commits what each field holds, then the tool, unless a value was refused.
    fn popup_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, keys)) = self.popup_parts(cx) else { return };
        for key in &keys {
            self.commit(key, window, cx);
        }
        if keys.iter().any(|k| self.inspector_problem(k).is_some()) {
            return cx.notify();
        }
        self.viewport.update(cx, |v, cx| v.finish(true, cx));
    }

    /// Tab on a fillet or chamfer, FC1's flipKind: what the field holds is taken first and a refused value flips
    /// nothing, then the treatment flips and its field takes focus.
    pub(in crate::shell) fn popup_flip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, keys)) = self.popup_parts(cx) else { return };
        for key in &keys {
            self.commit(key, window, cx);
        }
        if keys.iter().any(|k| self.inspector_problem(k).is_some()) {
            return cx.notify();
        }
        self.viewport.update(cx, |v, cx| {
            if let Err(why) = v.flip_treatment(cx) {
                v.say(why, cx);
            }
        });
        FOCUSED.with(|f| f.borrow_mut().take());
        cx.notify();
    }

    fn popup_cancel(&mut self, cx: &mut Context<Self>) {
        self.viewport.update(cx, |v, cx| {
            if !v.escape_local(cx) {
                v.finish(false, cx)
            }
        });
    }

    /// The shell's key hook for a shown popup: Tab, Enter and Esc, Alt+S for Extrude's Symmetric, and the keys the
    /// running tool answers that a focused field would otherwise take as typing.
    pub(in crate::shell) fn popup_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(popup) = self.tool_popup(cx) else { return false };
        // The flip ran in the shell's interceptor, before the root's Tab binding walks focus away.
        if ks.key == "tab" && popup_blend(self, cx) {
            return true;
        }
        if ks.modifiers.alt && ks.key == "s" {
            if popup_chip_of(self, cx) == Some(ChipSpec::Symmetric) {
                self.popup_chip(ChipSpec::Symmetric, cx);
                return true;
            }
            return false;
        }
        if popup.focused(window, cx).is_some() && matches!(ks.key.as_str(), "[" | "]" | "x" | "c") {
            return self.viewport.update(cx, |v, cx| crate::shell::tool_card::tool_key(v, &ks.key, cx));
        }
        match popup.key(ks, window, cx) {
            Some(Act::Walked) => true,
            Some(Act::Commit) => {
                self.popup_commit(window, cx);
                true
            }
            Some(Act::Cancel) => {
                self.popup_cancel(cx);
                true
            }
            None => false,
        }
    }
}

pub(in crate::shell) fn popup_blend(s: &Shell, cx: &App) -> bool {
    let v = s.viewport.read(cx);
    let ty = v.running().and_then(|r| crate::tools::feature(v.doc()?, &r.feature)?.get("type")?.as_str());
    ty.is_some_and(crate::tools::treatment::is_blend)
}

fn popup_chip_of(s: &Shell, cx: &App) -> Option<ChipSpec> {
    let v = s.viewport.read(cx);
    let f = crate::tools::feature(v.doc()?, &v.running()?.feature)?;
    spec::spec(popup_type(f)?)?.1
}
