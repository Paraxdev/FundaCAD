//! The running feature tool's popup in the shell: its fields are the tool's own number rows, so typing commits through
//! the same check and undo step as the History inspector, and its switch sets the same option.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::*;
use serde_json::{json, Map, Value};

use super::tools::{self as spec, ChipSpec};
use super::{Act, Field, ValuePopup};
use crate::i18n;
use crate::inspector::Row;
use crate::prefs::units;
use crate::shell::Shell;
use crate::theme::Theme;
use crate::tools;
use crate::viewport::{CarryOn, PopupCommit, PopupPicked, Viewport};

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;

/// A popup's id, field keys and inputs.
type Shown = (SharedString, Vec<String>, Vec<EntityId>);

thread_local! {
    /// The showing that last took focus, its field keys and inputs, so a popup takes focus once and not on every
    /// frame, and gives it back when it goes.
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    /// The edge drag's popup last shown, so its profile panel is dropped when another takes its place.
    static EDGE_SHOWN: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

/// How far right of and below the cursor the popup rides during a drag, DimInput.position's cursor offset.
const FOLLOW_GAP: f32 = 16.;

/// A click on the view that commits the popup tool enters what its fields hold first, as the tick does.
pub fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut Context<Shell>) {
    cx.subscribe_in(viewport, window, |this, _, _: &PopupCommit, window, cx| this.popup_commit(false, window, cx))
        .detach();
    cx.subscribe_in(viewport, window, |this, _, _: &PopupPicked, window, cx| this.popup_refocus(window, cx)).detach();
}

/// The running feature's type when it takes the popup.
pub fn popup_type(f: &Value) -> Option<&str> {
    let ty = f.get("type").and_then(Value::as_str)?;
    let shown_as = |test: fn(&Map<String, Value>) -> bool| f.as_object().is_some_and(test);
    if ty == "thread" && shown_as(crate::tools::thread::standard::standard) || shown_as(crate::tools::cutters::only) {
        return None;
    }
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
        // As beginStopPick hides the distance box, Enter must not commit a plain distance while the stop face is picked.
        if run.missing(doc).is_some() || run.arm == Some(crate::tools::build::UP_TO) {
            return None;
        }
        let id = run.feature.clone();
        let following = v.move_drag_cursor().is_some();
        let (at, beside) = match v.move_drag_cursor() {
            Some((cursor, view)) => (Some(super::room::follow_at(cursor, view, FOLLOW_GAP, crate::theme::S_3)), None),
            None => v.popup_place().unzip(),
        };
        let rows = self.source.as_ref().map(|d| self.tool_rows(d, &id, cx)).unwrap_or_default();
        let mut popup = ValuePopup::new(format!("tool:{id}")).at(at).beside(beside).following(following);
        let mut keys = Vec::new();
        for s in fields {
            let text = rows.iter().find_map(|r| match r {
                Row::Text { field, .. } if *field == s.field => Some(crate::shell::inspector::text_key(&id, field)),
                _ => None,
            });
            if let Some((key, input)) = text.and_then(|k| self.fields.get(&k).map(|f| (k, f))) {
                popup =
                    popup.field(Field::new(s.label.text(), "").named(s.field).free_text().input(input.input.clone()));
                keys.push(key);
                continue;
            }
            let Some(n) = rows.iter().find_map(|r| match r {
                Row::Number(n) if n.field == s.field => Some(n),
                _ => None,
            }) else {
                continue;
            };
            let label = crate::shell::radial_size::label(n).map_or_else(|| s.label.text(), str::to_owned);
            let mut field = Field::new(label, n.kind.unit()).named(s.field).icon(s.icon);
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
        let (measured, round) = (v.offset_thickness().is_some(), v.round_push());
        let chips = chip.into_iter().chain(spec::more_chips(ty).iter().copied());
        let sketches = crate::tools::sketch_move::carries(&f);
        let styled = crate::shell::text_fonts::next_style(&f, v.fonts()).is_some();
        let fits = |c: &ChipSpec| match c {
            ChipSpec::Total => measured,
            ChipSpec::Copy => !sketches,
            ChipSpec::Mode => !round,
            ChipSpec::Style => styled,
            _ => true,
        };
        for chip in chips.filter(fits) {
            let (label, on) = spec::chip_face(chip, &f);
            let shell = cx.entity().downgrade();
            if chip == ChipSpec::Profile {
                let (target, popup_id) = (id.clone(), SharedString::from(format!("tool:{id}")));
                let set: super::profile_chip::SetProfile = Rc::new(move |p, cx| {
                    let target = target.clone();
                    let _ =
                        shell.update(cx, |s, cx| s.apply_option(target, "profile", super::blend::profile_value(p), cx));
                });
                // The chip draws its own glyph and value.
                popup = popup.chip_wrapped("", on, super::profile_chip::wrap(popup_id, super::blend::profile(&f), set));
                continue;
            }
            if chip == ChipSpec::Continuity {
                let (target, popup_id) = (id.clone(), SharedString::from(format!("tool:{id}")));
                let set: super::continuity_chip::SetContinuity = Rc::new(move |c, cx| {
                    let target = target.clone();
                    let _ = shell.update(cx, |s, cx| s.apply_option(target, "continuity", c, cx));
                });
                let (level, flat) = (super::continuity_chip::level_of(&f), super::blend::is_flat(&f));
                let wrap = super::continuity_chip::wrap(popup_id, level, flat, set);
                popup = popup.chip_wrapped("", on && !flat, wrap);
                continue;
            }
            popup = popup.chip(label, on, move |_, cx| {
                let _ = shell.update(cx, |s, cx| s.popup_chip(chip, cx));
            });
            if let Some(tip) = spec::chip_tip(chip, &f) {
                popup = popup.tip(tip);
            }
            if let Some(name) = spec::chip_icon(chip) {
                popup = popup.chip_icon(name);
            }
        }
        if !crate::ui::compact::on() && self.beside_popup(cx).is_some() {
            let on = crate::shell::tool_float::shown();
            popup = popup
                .chip(i18n::t("tool.settings"), on, |window, _| {
                    crate::shell::tool_float::toggle_shown();
                    window.refresh();
                })
                .chip_icon("settings");
        }
        let v = self.viewport.read(cx);
        let problem = keys.iter().find_map(|k| self.inspector_problem(k)).or_else(|| v.tool_refusal());
        Some((popup.problem(problem.map(SharedString::from)), keys))
    }

    pub(in crate::shell) fn runs_a_popup(&self, cx: &App) -> bool {
        let v = self.viewport.read(cx);
        let f = v.running().zip(v.doc()).and_then(|(r, d)| crate::tools::feature(d, &r.feature));
        f.and_then(popup_type).is_some()
    }

    /// The rows of the running tool that its value popup leaves out, for the settings card. None without one to change,
    /// while the tool waits for its first pick, and for a tool without a popup.
    pub(in crate::shell) fn beside_popup(&self, cx: &App) -> Option<Vec<Row>> {
        let v = self.viewport.read(cx);
        let (run, doc) = (v.running()?, v.doc()?);
        let ty = popup_type(crate::tools::feature(doc, &run.feature)?)?;
        if run.missing(doc).is_some() && run.arm != Some(crate::tools::build::UP_TO) {
            return None;
        }
        let blend = v.blend_members();
        let mut rows = self.source.as_ref().map(|d| self.tool_rows(d, &run.feature, cx)).unwrap_or_default();
        // A blend's card lists its edges one by one.
        rows.retain(|r| spec::beside(ty, r) && !(blend.is_some() && matches!(r, Row::Target { .. })));
        // The popup says why the step does not build.
        let refused = v.tool_refusal().is_some();
        rows.retain(|r| !(refused && matches!(r, Row::Note { .. })));
        let edges = blend.is_some_and(|m| !m.rows.is_empty());
        (edges || spec::changes(&rows)).then_some(rows)
    }

    fn popup_chip(&mut self, chip: ChipSpec, cx: &mut Context<Self>) {
        if chip == ChipSpec::Total {
            crate::shell::offset_total::toggle();
            // The field is a different input once toggled, so the popup shows afresh and focuses it.
            SHOWN.take();
            return cx.notify();
        }
        if chip == ChipSpec::StopAtContact {
            self.viewport.update(cx, |v, cx| v.toggle_contact_stop(cx));
            return cx.notify();
        }
        let Some(id) = self.tool_feature(cx) else { return };
        let Some(f) = self.viewport.read(cx).doc().and_then(|d| crate::tools::feature(d, &id)).cloned() else {
            return;
        };
        let Some((field, mut value)) = spec::chip_press(chip, &f) else { return };
        if chip == ChipSpec::Style {
            let next = crate::shell::text_fonts::next_style(&f, self.viewport.read(cx).fonts());
            value = next.map_or(value, Value::from);
        }
        self.apply_option(id, field, value, cx);
    }

    fn popup_operation(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.tool_feature(cx) else { return false };
        let f = self.viewport.read(cx).doc().and_then(|d| crate::tools::feature(d, &id)).cloned();
        let Some(op) = f.as_ref().and_then(spec::next_operation) else { return false };
        self.viewport.update(cx, |v, _| v.pin_operation());
        self.apply_option(id, "operation", json!(op), cx);
        true
    }

    /// The popup's element, focused on its first field the first frame it shows.
    pub(in crate::shell) fn popup_card(
        &self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some((mut popup, keys)) = self.popup_parts(cx) else {
            if let Some((_, keys, _)) = SHOWN.take() {
                self.popup_release(&keys, window, cx);
            }
            return self.edge_popup_card(t, window, cx);
        };
        // Keep a grip only on a running tool's settings. Edge drags, section
        // readouts and sketch dimensions use their own popup paths.
        super::grip::attach_by(&mut popup, &self.viewport, true, window, cx);
        let inputs: Vec<EntityId> = popup.inputs().iter().map(|i| i.entity_id()).collect();
        let was = SHOWN.replace(Some((popup.id().clone(), keys, inputs.clone())));
        // A rebuild that adds a body replaces the inputs, which would leave focus on one that is gone.
        let lost = was.as_ref().is_some_and(|(.., old)| *old != inputs) && popup.focused(window, cx).is_none();
        // The edge popup's id repeats for the same edge, so one shown again after this one starts afresh.
        let edge_was = EDGE_SHOWN.take().is_some();
        if edge_was || lost || was.is_none_or(|(id, ..)| &id != popup.id()) {
            super::profile_chip::forget();
            super::continuity_chip::forget();
            if !lost {
                super::TAPPED.set(false);
            }
            let first = popup.clone();
            window.defer(cx, move |window, cx| {
                if keys_reach(false, &window.context_stack()) {
                    first.focus_first(window, cx)
                }
            });
        }
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |window, cx| {
                let _ = ok.update(cx, |s, cx| s.popup_commit(true, window, cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |s, cx| s.popup_cancel(cx));
            },
        ))
    }

    /// The edge drag's popup, FundaCAD 1's dim box on the direct entry: the size from the handle or the keys, which
    /// the view's own keys type, and on a fillet the profile chip and the continuity switch.
    fn edge_popup(&self, cx: &mut Context<Self>) -> Option<ValuePopup> {
        let r = self.viewport.read(cx).edge_readout()?;
        let id: SharedString = format!("edge:{}", r.id).into();
        let unit = crate::inspector::Kind::Length.unit();
        let mut popup = ValuePopup::new(id.clone()).at(Some(r.at)).beside(Some(r.beside)).field(
            Field::new(r.name, unit)
                .named(if r.fillet { "radius" } else { "distance" })
                .text(r.value)
                .on_tap(self.value_tap()),
        );
        if r.fillet {
            let profile = super::blend::profile(&r.feature);
            let vp = self.viewport.downgrade();
            let set: super::profile_chip::SetProfile = Rc::new(move |p, cx| {
                let _ = vp.update(cx, |v, cx| v.set_edge_option("profile", super::blend::profile_value(p), cx));
            });
            popup = popup.chip_wrapped("", profile.abs() >= 1e-6, super::profile_chip::wrap(id.clone(), profile, set));
            let level = super::continuity_chip::level_of(&r.feature);
            let vp = self.viewport.downgrade();
            let set: super::continuity_chip::SetContinuity = Rc::new(move |c, cx| {
                let _ = vp.update(cx, |v, cx| v.set_edge_option("continuity", c, cx));
            });
            let flat = super::blend::is_flat(&r.feature);
            let wrap = super::continuity_chip::wrap(id.clone(), level, flat, set);
            popup = popup.chip_wrapped("", level != "G1" && !flat, wrap);
        }
        Some(popup.problem(r.refusal.map(SharedString::from)))
    }

    fn edge_popup_card(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(mut popup) = self.edge_popup(cx) else {
            super::profile_chip::forget();
            super::continuity_chip::forget();
            EDGE_SHOWN.take();
            return self.sketch_popup_card(t, window, cx);
        };
        if EDGE_SHOWN.replace(Some(popup.id().clone())).as_ref() != Some(popup.id()) {
            super::profile_chip::forget();
            super::continuity_chip::forget();
        }
        super::grip::attach_by(&mut popup, &self.viewport, false, window, cx);
        let (ok, cancel) = (self.viewport.downgrade(), self.viewport.downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| v.edge_ok(cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| v.edge_cancel(cx));
            },
        ))
    }

    fn value_tap(&self) -> impl Fn(&mut Window, &mut App) + 'static {
        let vp = self.viewport.downgrade();
        move |_, cx| drop(vp.update(cx, |v, cx| v.value_tapped(cx)))
    }

    /// The sketch's X and Y box, text only: the viewport's keys type it, so it never takes focus or popup keys.
    fn sketch_popup(&self, cx: &mut Context<Self>) -> Option<ValuePopup> {
        let (h, at, beside) = self.viewport.read(cx).sketch_readout()?;
        let fields = h.rows.into_iter().enumerate().map(|(i, r)| {
            let vp = self.viewport.downgrade();
            Field::new(r.label, r.unit)
                .icon(r.icon)
                .text(r.text)
                .keyed(true)
                .active(r.active)
                .held(r.held)
                .on_tap(move |_, cx| drop(vp.update(cx, |v, cx| v.sketch_field_tapped(i, cx))))
        });
        let popup = fields.fold(ValuePopup::new(h.id).at(Some(at)).beside(Some(beside)), ValuePopup::field);
        // A finger draws under a box beside the point, so it stands at the top of the view instead.
        let popup = match crate::ui::for_fingers(cx) {
            true => popup.docked(super::room::dock(self.viewport.read(cx).win.bounds, crate::theme::S_3)),
            false => popup,
        };
        Some(popup.problem(h.problem.map(SharedString::from)))
    }

    fn sketch_popup_card(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(popup) = self.sketch_popup(cx) else { return self.section_popup_card(t, window, cx) };
        let (ok, cancel) = (self.viewport.downgrade(), self.viewport.downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| v.sketch_box_ok(cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| v.sketch_box_cancel(cx));
            },
        ))
    }

    /// The offset of the cut whose arrow shows. Its tick and its cross both keep the cut, as Enter and Esc do.
    fn section_popup_card(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(r) = self.viewport.read(cx).section_readout() else { return self.len_popup_card(t, window, cx) };
        let field = Field::new(i18n::t("field.offset"), units::current().id())
            .icon(Some("offsetPlane"))
            .text(r.text)
            .keyed(true)
            .active(true)
            .held(r.held)
            .on_tap(self.value_tap());
        let mut popup = ValuePopup::new("section").at(Some(r.at)).beside(Some(r.beside)).field(field);
        super::grip::attach_by(&mut popup, &self.viewport, false, window, cx);
        let (ok, cancel) = (self.viewport.downgrade(), self.viewport.downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| v.keep_section(cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| v.keep_section(cx));
            },
        ))
    }

    /// The size typed on a selected edge or a dragged face.
    fn len_popup_card(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = self.viewport.read(cx);
        let r = v.len_readout()?;
        let field = Field::new(v.len_label(), v.len_unit()).text(r.text).keyed(true).active(true).held(r.held);
        let popup = ValuePopup::new("edge-length").at(Some(r.at)).beside(Some(r.beside)).field(field);
        let mut popup = popup.problem(v.len_problem().map(SharedString::from));
        super::grip::attach_by(&mut popup, &self.viewport, false, window, cx);
        let (ok, cancel) = (self.viewport.downgrade(), self.viewport.downgrade());
        Some(popup.render(
            t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| v.len_enter(cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| v.len_escape(cx));
            },
        ))
    }

    /// Enters what the running tool's popup fields hold, as Enter would before the tool ends. False when a value was
    /// refused, so the tool keeps running.
    pub(in crate::shell) fn popup_enter_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, keys)) = self.popup_parts(cx) else { return true };
        for key in &keys {
            self.commit(key, window, cx);
        }
        let ok = !keys.iter().any(|k| self.inspector_problem(k).is_some());
        if !ok {
            cx.notify();
        }
        ok
    }

    /// Commits what each field holds, then the tool, unless a value was refused. An Enter or the tick that gave a
    /// body move a value keeps it running, as moveTool.ts settleTyped reopens.
    fn popup_commit(&mut self, step: bool, window: &mut Window, cx: &mut Context<Self>) {
        let carry = self.viewport.update(cx, |v, _| v.take_carry_on());
        let keys = self.popup_parts(cx).map(|(_, keys)| keys).unwrap_or_default();
        let before = self.viewport.read(cx).doc().cloned();
        for key in &keys {
            self.commit(key, window, cx);
        }
        if keys.iter().any(|k| self.inspector_problem(k).is_some()) {
            if carry.is_some() {
                self.viewport.update(cx, |v, cx| v.say(i18n::t("carry.badValue"), cx));
            }
            return cx.notify();
        }
        if let Some(carry) = carry {
            return self.carry_on(carry, cx);
        }
        if step && self.viewport.update(cx, |v, _| v.move_entered(before.as_ref())) {
            self.sync(window, cx);
            for key in &keys {
                self.popup_reset(key, window, cx);
            }
            return cx.notify();
        }
        self.viewport.update(cx, |v, cx| v.finish(true, cx));
    }

    /// Commits the tool for a carry, then selects the target and starts its tool, app/carryOn.ts land.
    fn carry_on(&mut self, carry: CarryOn, cx: &mut Context<Self>) {
        let landed = self.viewport.update(cx, |v, cx| {
            v.finish_for_carry(cx);
            v.running().is_none() && v.carry_land(&carry.land, cx)
        });
        if let Some(tool) = tools::TOOLS.iter().find(|t| t.id == carry.tool).filter(|_| landed) {
            crate::shell::tool_card::start(&self.viewport, tool, cx);
        }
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
        // The flipped field is new, so the popup shows afresh and focuses it from the shell.
        SHOWN.take();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Gives focus back to the shell from a field of a popup that went, its text first set to what the field now
    /// means, so the blur that follows enters nothing: not a value Esc threw away, nor one undo took back since. Done
    /// while the frame without the popup is built, the blur is sent before anything deferred to after it.
    fn popup_release(&self, keys: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let held: Vec<&String> = keys
            .iter()
            .filter(|k| self.fields.get(*k).is_some_and(|f| f.input.focus_handle(cx).is_focused(window)))
            .collect();
        if held.is_empty() {
            return;
        }
        for key in held {
            self.popup_reset(key, window, cx);
        }
        window.focus(&self.focus, cx);
    }

    /// Puts what the field `key` means back in it, for a field focus kept from the sync.
    fn popup_reset(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.inspector_text(key, cx).or_else(|| self.texts().remove(key));
        if let (Some(field), Some(text)) = (self.fields.get(key), text) {
            if field.input.read(cx).value() != text {
                field.input.update(cx, |i, cx| i.set_value(text, window, cx));
            }
        }
    }

    fn popup_cancel(&mut self, cx: &mut Context<Self>) {
        self.viewport.update(cx, |v, cx| {
            if !v.escape_local(cx) {
                v.finish(false, cx)
            }
        });
    }

    /// Back into the value box after a pick, which left the keyboard on the model.
    fn popup_refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.tool_popup(cx) else { return };
        if popup.focused(window, cx).is_none() && keys_reach(false, &window.context_stack()) {
            popup.focus_first(window, cx);
        }
    }

    /// Whether the keyboard is in a number field of the running tool's box.
    pub(in crate::shell) fn in_value_box(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some((popup, keys)) = self.popup_parts(cx) else { return false };
        let held = popup.focused(window, cx).and_then(|at| keys.get(at));
        held.is_some_and(|k| !k.starts_with("text:"))
    }

    /// The extrude's profile walk while it picks, ahead of the popup a Ctrl-click gathering shows, as its Enter
    /// begins the drag rather than committing at no depth.
    pub(in crate::shell) fn walk_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.walk_hears(ks, window, cx)
            && self.viewport.update(cx, |v, cx| v.profile_walk_key(&ks.key, ks.modifiers.shift, cx))
    }

    fn walk_hears(&self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        let held = self.tool_popup(cx).and_then(|p| p.focused(window, cx));
        if m.control
            || m.alt
            || m.platform
            || (held.is_some() && ks.key == "space" && !self.viewport.read(cx).walk_adds())
        {
            return false;
        }
        keys_reach(held.is_some(), &window.context_stack()) && !own_key(ks, window, cx)
    }

    /// `walk_key` for the shell's hook, where a Tab the interceptor stepped by comes past once more.
    pub(in crate::shell) fn walk_key_hook(
        &mut self,
        ks: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match ks.key.as_str() {
            "tab" => self.walk_hears(ks, window, cx) && self.viewport.read(cx).walks_profiles(),
            _ => self.walk_key(ks, window, cx),
        }
    }

    /// The shell's key hook for a shown popup: Tab, Enter and Esc, Alt+S for Extrude's Symmetric and Alt+O for its
    /// operation, and the keys the running tool answers that a focused field would otherwise take as typing.
    pub(in crate::shell) fn popup_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((popup, keys)) = self.popup_parts(cx) else { return false };
        let held = popup.focused(window, cx);
        if !keys_reach(held.is_some(), &window.context_stack()) || own_key(ks, window, cx) {
            return false;
        }
        // Letters typed into a text field are the text, not the tool's keys.
        let held = held.filter(|at| !keys.get(*at).is_some_and(|k| k.starts_with("text:")));
        // The shell's interceptor already answered Tab, and the hook still sees the key after it.
        let m = ks.modifiers;
        if ks.key == "tab" && !(m.control || m.alt || m.platform || m.function) {
            return true;
        }
        if ks.modifiers.alt && ks.key == "s" {
            if popup_chip_of(self, cx) == Some(ChipSpec::Symmetric) {
                self.popup_chip(ChipSpec::Symmetric, cx);
                return true;
            }
            return false;
        }
        if ks.modifiers.alt && ks.key == "o" {
            return self.popup_operation(cx);
        }
        // T is typed while the field spells a parameter name, as dimInput.ts typesText.
        let stop = |at: &usize| {
            ks.key == "t"
                && keys
                    .get(*at)
                    .and_then(|k| self.fields.get(k))
                    .is_some_and(|f| !f.input.read(cx).value().chars().any(char::is_alphabetic))
        };
        if let Some(at) = held.filter(|at| matches!(ks.key.as_str(), "[" | "]" | "x" | "c") || stop(at)) {
            if !self.viewport.update(cx, |v, cx| crate::shell::tool_card::tool_key(v, &ks.key, cx)) {
                return matches!(ks.key.as_str(), "[" | "]") && self.viewport.update(cx, |v, cx| v.refuse_step(cx));
            }
            // The sync leaves a focused field alone, so the count a key just changed would show stale and Enter
            // would put the old one back.
            if let Some(key) = keys.get(at).cloned() {
                self.sync(window, cx);
                self.popup_reset(&key, window, cx);
            }
            return true;
        }
        let by = match ks.key.as_str() {
            "up" => 1,
            "down" => -1,
            "pageup" => 10,
            "pagedown" => -10,
            _ => 0,
        };
        let m = ks.modifiers;
        if let Some(key) = held.filter(|_| by != 0 && !(m.alt || m.control || m.platform)).and_then(|at| keys.get(at)) {
            if self.popup_step(&key.clone(), by, m.shift, window, cx) {
                return true;
            }
        }
        match popup.key(ks, window, cx) {
            Some(Act::Walked) => true,
            Some(Act::Commit) => {
                self.popup_commit(true, window, cx);
                true
            }
            Some(Act::Cancel) if super::close_panels() => {
                cx.notify();
                true
            }
            Some(Act::Cancel) => {
                self.popup_cancel(cx);
                true
            }
            None => false,
        }
    }

    fn runs_without_popup(&self, cx: &App) -> bool {
        let v = self.viewport.read(cx);
        let ty = v.running().and_then(|r| crate::tools::feature(v.doc()?, &r.feature)?.get("type")?.as_str());
        ty.is_some_and(|ty| ty == "curve" || crate::plugins::forms::form(ty).is_some())
    }

    /// Enter keeps the step of a plugin form or a curve, which has no popup to take it. A held key does not
    /// count, it may have started the tool.
    pub(in crate::shell) fn form_enter(&mut self, ev: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let keep = ev.keystroke.key == "enter"
            && !ev.is_held
            && !ev.keystroke.modifiers.modified()
            && keys_reach(false, &window.context_stack())
            && self.runs_without_popup(cx)
            && {
                let v = self.viewport.read(cx);
                v.running().zip(v.doc()).is_some_and(|(r, d)| r.missing(d).is_none())
            };
        if keep {
            self.viewport.update(cx, |v, cx| v.finish(true, cx));
        }
        keep
    }

    /// Gives the keys back once a form's or the settings card's row took its value, so the next Enter keeps the step.
    pub(in crate::shell) fn form_entered(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if key == crate::shell::view_controls::screenshot::NAME {
            return self.add_shot_preset(window, cx);
        }
        if key.starts_with("version:") {
            return self.version_entered(key, window, cx);
        }
        if self.inspector_problem(key).is_some() {
            return;
        }
        if self.runs_without_popup(cx) {
            window.focus(&self.focus, cx);
            return;
        }
        // History shows other steps' rows, their Enter ends there.
        let run = self.viewport.read(cx).running().map(|r| r.feature.clone());
        if !run.is_some_and(|id| ["f", "text"].iter().any(|k| key.starts_with(&format!("{k}:{id}:")))) {
            return;
        }
        if let Some((popup, keys)) = self.popup_parts(cx) {
            // From the settings card back to the value, whose Enter keeps the step.
            if !keys.iter().any(|k| k == key) {
                popup.focus_first(window, cx);
            }
        }
    }
}

pub(in crate::shell) fn popup_blend(s: &Shell, cx: &App) -> bool {
    let v = s.viewport.read(cx);
    let ty = v.running().and_then(|r| crate::tools::feature(v.doc()?, &r.feature)?.get("type")?.as_str());
    ty.is_some_and(crate::tools::treatment::is_blend)
}

/// Whether a key reaches the popup: always from its own field, else only while no dialog, menu or other field is
/// typed in, those keep their own Tab, Enter and Esc.
pub(in crate::shell) fn keys_reach(held: bool, stack: &[KeyContext]) -> bool {
    held || !crate::shell::tool_card::typed_elsewhere(stack)
}

/// Enter and Space act on the menu bar, Tools, History or Items once the keyboard moved there, not on the running tool.
fn own_key(ks: &Keystroke, window: &Window, cx: &App) -> bool {
    ["enter", "space"].contains(&ks.key.as_str()) && crate::shell::regions::off_model(window, cx)
}

fn popup_chip_of(s: &Shell, cx: &App) -> Option<ChipSpec> {
    let v = s.viewport.read(cx);
    let f = crate::tools::feature(v.doc()?, &v.running()?.feature)?;
    spec::spec(popup_type(f)?)?.1
}
