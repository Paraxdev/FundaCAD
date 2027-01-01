//! The pending sketch pattern's floating value popup, FundaCAD 1's DimInput for patternFlow.ts: its counts, diameter
//! or angle by the pattern's centre, Tab walks them, Enter or a click commits, Esc keeps a fresh pattern or restores an
//! edited one, the cross drops a fresh one.

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::Viewport;
use crate::i18n::{self, tr};
use crate::inspector::fields::Kind;
use crate::shell::value_popup::{self, Field, ValuePopup};
use crate::sketch::pattern::{fields, replicates, FieldDef, Pending, Unit};

/// A value as the field shows it, whole numbers without a point.
pub fn field_text(v: f64) -> String {
    let r = (v * 1e3).round() / 1e3;
    if r.fract() == 0. {
        format!("{r:.0}")
    } else {
        format!("{r}")
    }
}

/// A pattern's value in the marks the user writes numbers with.
pub(super) fn shown(q: &Pending, name: &str) -> String {
    q.value(name).map(|v| i18n::show_stored(&field_text(v), i18n::decimal_mark())).unwrap_or_default()
}

/// What `text` sets the field to, or why it sets nothing.
fn typed_value(q: &Pending, def: &FieldDef, text: &str) -> Result<f64, String> {
    let kind = match def.unit {
        Unit::Count(_) => Kind::Count,
        Unit::Length => Kind::Length,
        Unit::Angle => Kind::Angle,
    };
    // A formula or a parameter would be kept as the number it gives now, so only a number is taken.
    let read = i18n::read_typed(text.trim(), i18n::decimal_mark()).map_err(|e| e.to_string())?;
    if !crate::inspector::parse::literal(&read) {
        return Err(i18n::t("field.problem.notMeasurement"));
    }
    let v = crate::inspector::parse::parse(kind, text)?;
    let label = || i18n::t(def.label);
    match def.unit {
        Unit::Length if v <= 0. => Err(tr!("field.problem.positive", label = label())),
        Unit::Count(min) if v < min => Err(tr!("field.problem.atLeast", label = label(), min = min)),
        Unit::Count(_) if v > q.most(def.name) => {
            Err(tr!("field.problem.atMost", label = label(), max = q.most(def.name)))
        }
        _ => Ok(v),
    }
}

/// Why the text in a field is not the value the pattern has, none while it was not touched or is empty.
pub(super) fn field_problem(q: &Pending, def: &FieldDef, input: &Entity<InputState>, cx: &App) -> Option<String> {
    let text = input.read(cx).value();
    if text.trim().is_empty() || text == shown(q, def.name).as_str() {
        return None;
    }
    typed_value(q, def, &text).err()
}

impl Viewport {
    /// The popup for the pattern being placed or edited, its fields made the first frame it shows.
    pub(super) fn pattern_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(q) = self.sketch.as_ref().and_then(|e| e.pattern.clone()) else {
            if self.sketch_ui.pattern_fields.take().is_some() {
                self.sketch_ui.pattern_subs.clear();
                (self.sketch_ui.pattern_menu, self.sketch_ui.pattern_scrub) = (None, None);
                let focus = self.sketch_focus(cx);
                window.focus(&focus, cx);
            }
            return None;
        };
        if self.sketch_ui.pattern_fields.as_ref().is_none_or(|(id, _)| id != q.id()) {
            let mut made = Vec::new();
            self.sketch_ui.pattern_subs.clear();
            for def in fields(q.kind()) {
                let name = def.name;
                let text = shown(&q, name);
                let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
                let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| {
                    if !matches!(ev, InputEvent::Change) {
                        return;
                    }
                    let text = input.read(cx).value();
                    if let Some(p) = this.sketch.as_mut().and_then(|e| e.pattern.as_mut()) {
                        let v = typed_value(p, def, &text)
                            .ok()
                            .filter(|v| p.value(name).is_some_and(|now| (now - v).abs() > 1e-9));
                        if let Some(v) = v {
                            p.set(name, v);
                        }
                        cx.notify();
                    }
                });
                self.sketch_ui.pattern_subs.push(sub);
                made.push((name, input));
            }
            // An opened pattern leaves the keys with the sketch, so Delete removes it, see `pattern_key`.
            if let Some((_, first)) = made.first().filter(|_| q.original.is_none()) {
                let first = first.clone();
                window.defer(cx, move |window, cx| value_popup::focus_quietly(&first, window, cx));
            }
            self.sketch_ui.pattern_fields = Some((q.id().to_string(), made));
        }
        let (_, inputs) = self.sketch_ui.pattern_fields.clone()?;
        for (name, input) in &inputs {
            let focused = input.focus_handle(cx).is_focused(window);
            let want = shown(&q, name);
            // A replicating pattern changes only through its gizmo, so a typed field still follows the handles.
            let held = !replicates(q.kind()) && q.typed.iter().any(|t| t == name);
            if !focused && !held && input.read(cx).value() != want.as_str() {
                input.update(cx, |i, cx| i.set_value(want, window, cx));
            }
        }
        if replicates(q.kind()) {
            return Some(self.pattern_chips(&q, &inputs, window, cx));
        }
        let plane = self.sketch.as_ref()?.plane;
        let at = self.to_screen(plane.to_3d(q.centre).as_vec3()).map(|s| point(s.x + px(16.), s.y + px(16.)));
        let problem = fields(q.kind()).iter().zip(&inputs).find_map(|(def, (_, i))| field_problem(&q, def, i, cx));
        let mut popup = ValuePopup::new(format!("pattern:{}", q.id())).at(at).problem(problem.map(Into::into));
        for (def, (_, input)) in fields(q.kind()).iter().zip(&inputs) {
            let unit = match def.unit {
                Unit::Count(_) => "",
                Unit::Length => "mm",
                Unit::Angle => "°",
            };
            popup = popup.field(Field::new(i18n::t(def.label), unit).icon(def.icon).input(input.clone()));
        }
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(popup.render(
            &t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| {
                    if !v.pattern_refused(cx) {
                        v.sketch_do(cx, |e| e.pattern_commit());
                    }
                });
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| {
                    let fresh = |e: &crate::sketch::Editor| e.pattern.as_ref().is_some_and(|q| q.original.is_none());
                    if v.sketch.as_ref().is_some_and(fresh) {
                        v.sketch_do(cx, |e| e.pattern_delete());
                    } else {
                        v.escape_local(cx);
                    }
                });
            },
        ))
    }

    /// Whether a box of the open pattern shows a value the pattern did not take, which keeps it open.
    pub(super) fn pattern_refused(&self, cx: &App) -> bool {
        self.pattern_problem(cx).is_some()
    }

    /// Why that box is refused, with the value the pattern kept in its place.
    pub(super) fn pattern_problem(&self, cx: &App) -> Option<(String, String)> {
        let q = self.sketch.as_ref()?.pattern.as_ref()?;
        let (_, inputs) = self.sketch_ui.pattern_fields.as_ref().filter(|(id, _)| id == q.id())?;
        let mut boxes = fields(q.kind()).iter().zip(inputs);
        boxes.find_map(|(def, (_, i))| Some((field_problem(q, def, i, cx)?, shown(q, def.name))))
    }

    /// Tab and Shift-Tab between the pending pattern's fields, a digit into the first while
    /// none has the focus, and Esc from inside one. True when it took the key.
    pub(super) fn pattern_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, inputs)) = self.sketch_ui.pattern_fields.clone().filter(|_| self.sketch_ui.typing.is_none())
        else {
            return false;
        };
        if self.sketch.as_ref().is_none_or(|e| e.pattern.is_none()) {
            return false;
        }
        let at = inputs.iter().position(|(_, i)| i.focus_handle(cx).is_focused(window));
        let in_sketch = self.sketch_focus(cx).is_focused(window);
        if at.is_none() && !in_sketch {
            return false;
        }
        let m = ks.modifiers;
        let digit = ks.key_char.as_ref().filter(|c| c.chars().all(|c| c.is_ascii_digit()) && !c.is_empty());
        if let Some(c) = digit.filter(|_| at.is_none() && !m.control && !m.alt && !m.platform) {
            let Some((_, first)) = inputs.first() else { return false };
            first.update(cx, |i, cx| {
                i.focus(window, cx);
                i.select_all(window, cx);
                i.replace(c.clone(), window, cx);
            });
            cx.stop_propagation();
            return true;
        }
        // The escape command does not run while a field has the focus.
        if ks.key == "escape" && at.is_some() {
            self.escape_local(cx);
            cx.stop_propagation();
            return true;
        }
        if ks.key == "enter" && self.pattern_refused(cx) {
            cx.stop_propagation();
            return true;
        }
        if ks.key != "tab" {
            return false;
        }
        let Some(next) = value_popup::walk(inputs.len(), at, ks.modifiers.shift) else { return false };
        inputs[next].1.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        cx.stop_propagation();
        true
    }
}
