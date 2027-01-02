//! The card of a running tool, FundaCAD 1's tool panel in the inspector's style: the feature's rows, the target being
//! picked, OK and Cancel. Also the tool commands, the selection filter keys, and repicking a feature's targets.

#[cfg(test)]
#[path = "tool_card_tests.rs"]
mod tests;

use std::cell::RefCell;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{tool_float, Shell};
use crate::commands::{register, Group};
use crate::i18n::{self, tr, Label};
use crate::inspector as model;
use crate::motion::{hover_bg, pop_in, prompt_in};
use crate::overlay::{self, Toast};
use crate::selection::{Filter, Pick, PickKind, Selection};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_SMALL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::tools::{self, Target};
use crate::ui::{chip, compact, reach, text};
use crate::viewport::{CanvasOpen, FreeformMade, GizmoGrab, MechanismMade, PointsPicked, Viewport};

pub(super) fn install(viewport: &Entity<Viewport>, shell: WeakEntity<Shell>, cx: &mut App) {
    for tool in tools::TOOLS.iter().filter(|t| !tools::HELD.contains(&t.id)) {
        let v = viewport.clone();
        register(cx, tool.id, Label::Key(tool.label), Group::Tools, move |_, cx| start(&v, tool, cx));
    }
    let filters =
        [("selmode-faces", Filter::Faces), ("selmode-bodies", Filter::Bodies), ("selmode-auto", Filter::Auto)];
    for (id, filter) in filters {
        let v = viewport.clone();
        register(cx, id, Label::Key(filter.key()), Group::Edit, move |_, cx| {
            v.update(cx, |v, cx| v.set_filter(filter, cx))
        });
    }
    let v = viewport.clone();
    register(cx, "selmode", Label::Command("command.selmode"), Group::Edit, move |_, cx| {
        v.update(cx, |v, cx| v.set_filter(v.filter().next(), cx))
    });
    let v = viewport.clone();
    let steps = shell.clone();
    cx.intercept_keystrokes(move |e, window, cx| {
        let k = &e.keystroke;
        if super::panel_keys::key_kept() {
            return cx.stop_propagation();
        }
        if steps.update(cx, |s, cx| s.step_take_key(k, e.is_held, window, cx)).unwrap_or(false) {
            return cx.stop_propagation();
        }
        let m = k.modifiers;
        // Shift = types + on most layouts.
        let key = if m.shift && (k.key == "=" || k.key_char.as_deref() == Some("+")) { "+" } else { k.key.as_str() };
        if m.secondary(cx) && k.key == "a" && !typed_elsewhere(&window.context_stack()) {
            if v.update(cx, |v, cx| v.freeform_pick_all(cx)) {
                return cx.stop_propagation();
            }
        }
        let held = m.control || m.alt || m.platform || m.function || (m.shift && key != "+");
        let typing = typed_elsewhere(&window.context_stack());
        let taken = !held && !typing && v.update(cx, |v, cx| tool_key(v, key, cx));
        if taken || steps.update(cx, |s, cx| s.step_key(k, typing, window, cx)).unwrap_or(false) {
            cx.stop_propagation();
        }
    })
    .detach();
    cx.subscribe(viewport, |v, grab: &GizmoGrab, cx| {
        start_from_gizmo(&v, cx);
        v.update(cx, |v, cx| v.grab_gizmo(grab, cx));
    })
    .detach();
    cx.subscribe(viewport, |v, done: &PointsPicked, cx| points_picked(&v, done, cx)).detach();
    cx.subscribe(viewport, |v, made: &MechanismMade, cx| {
        COMMITTING.set(Some(made.0.clone()));
        v.update(cx, |_, cx| cx.notify());
    })
    .detach();
    cx.subscribe(viewport, |v, made: &FreeformMade, cx| {
        COMMITTING.set(Some(made.0.clone()));
        v.update(cx, |_, cx| cx.notify());
    })
    .detach();
    let v = viewport.clone();
    register(cx, "compute-all", Label::Key("tool.computeAll"), Group::Tools, move |_, cx| {
        let words =
            if v.update(cx, |v, cx| v.compute_all(cx)) { "tool.computeAll.running" } else { "tool.openDocumentFirst" };
        toast(cx, i18n::t(words));
    });
    let v = viewport.clone();
    register(cx, "escape", Label::Key("common.cancel"), Group::Edit, move |_, cx| {
        let free = v.update(cx, |v, cx| match v.running().is_some() {
            _ if v.escape_local(cx) => false,
            true => {
                v.finish(false, cx);
                false
            }
            false => true,
        });
        if !free || super::render_dock::escape_picture(&v, cx) {
            return;
        }
        let card = v.update(cx, |v, cx| {
            let card = v.inspecting().card.is_some();
            match card {
                true => v.open_card(None, cx),
                false => v.clear_selection(cx),
            }
            card
        });
        if !card {
            let _ = shell.update(cx, |s, cx| s.clear_picked(cx));
        }
    });
}

/// Whether keys are kept from the running tool and the boxes on the model: `typing`, or a page covers the model.
pub(super) fn typed_elsewhere(stack: &[KeyContext]) -> bool {
    typing(stack) || stack.iter().any(|c| c.contains(crate::commands::COVERED))
}

/// A field or the number pad is typed in, or Home, a dialog, menu or palette is on top.
pub(super) fn typing(stack: &[KeyContext]) -> bool {
    super::numpad::editing_draft()
        || super::panel_keys::key_kept()
        || stack.iter().any(|c| ["Input", crate::commands::MODAL, crate::home::CONTEXT].iter().any(|k| c.contains(k)))
}

/// A key the running tool answers, kept from the key table: [ ] - + and up and down for a pattern's count, X for a
/// draft's pull axis, T for the face a Press/Pull stops at.
pub(super) fn tool_key(v: &mut Viewport, key: &str, cx: &mut Context<Viewport>) -> bool {
    if v.mirroring() {
        return v.mirror_key(key, cx);
    }
    if v.mechanism_picking() {
        return v.mechanism_key(key, cx);
    }
    if v.freeform_step().is_some() {
        return v.freeform_key(key, cx);
    }
    let Some(id) = v.running().map(|r| r.feature.clone()) else { return false };
    let Some(f) = v.doc().and_then(|d| tools::feature(d, &id)).cloned() else { return false };
    if let Some(stop) = tools::build::stop_pick(&f, key, v.round_push()) {
        v.set_arm(Some(stop), cx);
        return true;
    }
    let Some(new) = tools::press(&f, key, &v.shown_bodies()) else { return false };
    if let Err(why) = v.edit(move |d| tools::replace(d, &id, new.clone()), cx) {
        cx.defer(move |cx| toast(cx, why));
    }
    true
}

fn toast(cx: &mut App, words: String) {
    overlay::toast(cx, Toast::info(words));
}

/// Drops the selected faces the tool cannot follow, so it asks for a pick.
fn plane_picks(id: &str, sel: &Selection, flat: impl Fn(&Pick) -> bool) -> Selection {
    let mut sel = sel.clone();
    let round = match id {
        "midplane" | "plane-angle" | "axis-planes" => false,
        "axis-cylinder" => true,
        _ => return sel,
    };
    sel.picks.retain(|p| !matches!(p, Pick::Face { .. }) || flat(p) != round);
    sel
}

thread_local! {
    /// The feature of a tool added at once, selected in History once its run is over, as FundaCAD 1's
    /// selectFeature after a print toolbox tool commits. Kept off the Shell, which `start` cannot reach.
    static COMMITTING: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn start(viewport: &Entity<Viewport>, tool: &'static tools::Tool, cx: &mut App) {
    begin(viewport, tool, false, false, cx);
}

/// `start` for FundaCAD 1's print toolbox: added to the document at once when the selection already gave it what it
/// takes, and the new step selected so its values are edited in place, each edit its own undo step.
pub(crate) fn start_at_once(viewport: &Entity<Viewport>, tool: &'static tools::Tool, cx: &mut App) {
    begin(viewport, tool, true, false, cx);
}

/// Move begun by a press on the selection gizmo: the bodies stay selected and the run is ambient.
pub(crate) fn start_from_gizmo(viewport: &Entity<Viewport>, cx: &mut App) {
    let Some(tool) = tools::tool("move").filter(|_| viewport.read(cx).running().is_none()) else { return };
    begin(viewport, tool, false, true, cx);
    viewport.update(cx, |v, _| v.mark_ambient(true));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    Start,
    /// The tool asked for is the ambient Move itself, so it becomes a plain run.
    Claim,
    CommitFirst,
    Busy,
}

/// FC1's toolBusy over an ambient Move, from the running feature's type and whether its run is ambient.
pub(crate) fn ambient_step(running: Option<(&str, bool)>, tool: &str) -> Step {
    match running {
        None => Step::Start,
        Some(("move", true)) if tool == "move" => Step::Claim,
        Some((_, true)) => Step::CommitFirst,
        Some((_, false)) => Step::Busy,
    }
}

/// Claims or commits an ambient run ahead of a tool start or an Items selection.
pub(super) fn settle_ambient(viewport: &Entity<Viewport>, tool: Option<&str>, cx: &mut App) -> Step {
    let step = {
        let v = viewport.read(cx);
        let running = v.running().map(|r| {
            let ty = v.doc().and_then(|d| tools::feature(d, &r.feature)).and_then(|f| f.get("type")?.as_str());
            (ty.unwrap_or_default(), r.ambient)
        });
        ambient_step(running, tool.unwrap_or_default())
    };
    match step {
        Step::Claim => viewport.update(cx, |v, _| v.mark_ambient(false)),
        Step::CommitFirst => viewport.update(cx, |v, cx| v.finish(true, cx)),
        Step::Start | Step::Busy => {}
    }
    step
}

/// Whether the tool is done the moment it starts, with nothing left to pick.
pub(crate) fn done_at_once(boolean: bool, at_once: bool, start: &tools::Start) -> bool {
    (boolean || at_once) && start.arm().is_none()
}

/// The point tools' start once the last point is clicked, the selection no longer mattering.
fn points_picked(viewport: &Entity<Viewport>, done: &PointsPicked, cx: &mut App) {
    let Some(tool) = tools::tool(done.tool) else { return };
    match tools::from_points(done.tool, &done.spots) {
        Ok(start) => begin_with(viewport, tool, Some(start), false, false, cx),
        Err(why) => toast(cx, why),
    }
}

fn begin(viewport: &Entity<Viewport>, tool: &'static tools::Tool, at_once: bool, keep_selection: bool, cx: &mut App) {
    begin_with(viewport, tool, None, at_once, keep_selection, cx)
}

fn begin_with(
    viewport: &Entity<Viewport>,
    tool: &'static tools::Tool,
    ready: Option<tools::Start>,
    at_once: bool,
    keep_selection: bool,
    cx: &mut App,
) {
    if settle_ambient(viewport, Some(tool.id), cx) == Step::Claim {
        return;
    }
    if viewport.update(cx, |v, cx| v.carry_command(tool.id, cx)) {
        return;
    }
    if viewport.read(cx).sketching() {
        // As sketch_extrude, a sketch with nothing closed stays open and says so.
        if tool.id == "extrude" && !viewport.read(cx).sketch_has_area() {
            return viewport.update(cx, |v, cx| v.say(i18n::t("sketch.noArea"), cx));
        }
        match tool.id {
            // FC1's Finish & Extrude finishes and starts Extrude with nothing chosen, so a profile is clicked.
            "extrude" | "presspull" => viewport.update(cx, |v, cx| v.finish_sketch(cx)),
            _ => return toast(cx, "Finish the sketch first".into()),
        }
    }
    let v = viewport.read(cx);
    let Some(doc) = v.doc() else { return toast(cx, i18n::t("tool.openDocumentFirst")) };
    let boolean = tool.id.starts_with("boolean-");
    let joins = matches!(tool.id, "joint" | "mechanism");
    if (joins || tool.id == "emboss") && v.body_count() == 0 {
        return toast(cx, i18n::t("tool.needBody"));
    }
    if (boolean || joins) && v.body_count() < 2 {
        return toast(cx, tr!("tool.boolean.needTwo", tool = i18n::t(tool.label)));
    }
    if tool.id == "mechanism" {
        if let Err(why) = viewport.update(cx, |v, cx| v.start_mechanism(cx)) {
            toast(cx, why);
        }
        return;
    }
    if tool.id == "freeform" {
        if let Err(why) = viewport.update(cx, |v, cx| v.start_freeform(cx)) {
            toast(cx, why);
        }
        return;
    }
    if let ("move", [Pick::Plane { id }]) = (tool.id, v.selection().picks.as_slice()) {
        let id = id.clone();
        return match crate::sketch::Plane::named(&id) {
            Some(_) => toast(cx, i18n::t("tool.move.originPlane")),
            None => viewport.update(cx, |_, cx| cx.emit(CanvasOpen { id })),
        };
    }
    if let Some(why) = tools::whole::refusal(tool.id, v.body_count()) {
        return toast(cx, i18n::t(why));
    }
    let at_once = at_once || tools::whole::adds_at_once(tool.id);
    let mut sel = plane_picks(tool.id, v.selection(), |p| v.flat_face(p));
    if tool.id == "thicken" {
        sel.picks = v.whole_faces(&sel.picks);
    }
    if let Some(need) = ready.is_none().then(|| tools::points_needed(tool.id, &sel)).flatten() {
        let taken = tools::points_held(tool.id, &sel);
        if let Err(why) = viewport.update(cx, |v, cx| v.start_point_pick(tool.id, need, taken, cx)) {
            toast(cx, why);
        }
        return;
    }
    let started = match ready {
        Some(start) => Ok(tools::stamped(doc, start)),
        None => tools::started(tool, doc, &sel),
    };
    let (id, start) = match started {
        Ok(s) => s,
        Err(why) => return toast(cx, why),
    };
    let tools::Fitted { mut start, before } = tools::fit(tool.id, start, doc, &sel, &v.shown_bodies());
    if matches!(tool.id, "offset-plane" | "datum-plane") {
        let curved = matches!(sel.picks.first(), Some(p @ Pick::Face { .. }) if !v.flat_face(p));
        tools::datum::touch(&mut start.feature, curved);
    }
    if tool.id == "hole" {
        if let Some(p) = sel.of(PickKind::Face).first().filter(|p| v.flat_face(p)) {
            tools::build::track_hole_face(&mut start.feature, p);
        }
    }
    if tool.id == "thread" && !tools::empty(&start.feature, "face") {
        let round = sel.of(PickKind::Face).first().and_then(|p| v.round_face(p));
        tools::thread::seat_or_drop(&mut start.feature, round.as_ref());
    }
    if let Err(why) = v.datum_seat(&mut start.feature, &start.need) {
        return toast(cx, i18n::t(why));
    }
    let sketches = tools::sketch_move::ids(&start.feature);
    if tool.id == "move" && v.body_count() == 0 && sketches.is_empty() {
        return toast(cx, i18n::t("tool.move.needBodyOrSketch"));
    }
    let alone = tools::sketch_move::alone(&start.feature);
    let label = match sketches.as_slice() {
        [one] if alone => tr!("step.label.move", step = crate::timeline::labels::name_of(doc, one)),
        many if alone => tr!("step.label.moveMany", n = many.len()),
        _ => {
            let mut shown = doc.clone();
            let _ = tools::insert(&mut shown, start.feature.clone());
            tr!("step.label.add", step = crate::timeline::labels::name_of(&shown, &id))
        }
    };
    let feature = start.feature.clone();
    let pushes = feature["type"] == "press-pull";
    let offered = tools::offer(tool.id, &sel);
    let begun = viewport.update(cx, |v, cx| {
        let need = start.need.clone();
        let step = id.clone();
        v.begin_tool(
            i18n::t(tools::treatment::title(tool.id).unwrap_or(tool.label)),
            label,
            id.clone(),
            need,
            move |d| {
                before.iter().try_for_each(|b| tools::insert(d, b.clone()))?;
                tools::insert(d, feature.clone())?;
                // The engine would move the active body for a move that names none.
                match alone {
                    true => crate::timeline::ops::set_suppressed(d, std::slice::from_ref(&step), true),
                    false => Ok(()),
                }
            },
            cx,
        )?;
        if !keep_selection {
            v.lend_selection(cx);
        }
        if at_once {
            COMMITTING.set(Some(id.clone()));
        }
        match start.arm() {
            // A boolean with its bodies picked is done at once, as in FundaCAD 1.
            _ if done_at_once(boolean, at_once, &start) => v.finish(true, cx),
            // A preselection may be part of a loop. Keep the existing picks editable until Apply.
            None if tools::along::unset(&start.feature) => v.set_arm(Some(tools::along::ALONG), cx),
            None if tool.id == "fill-surface" => v.set_arm(Some(tools::build::EDGES), cx),
            None => match offered {
                Some(t) => v.offer_arm(t, cx),
                None => v.set_arm(None, cx),
            },
            arm => v.set_arm(v.unfilled(arm), cx),
        }
        Ok::<(), String>(())
    });
    match begun {
        Err(why) => toast(cx, why),
        Ok(()) if pushes && tools::build::leaves_faces_out(&sel) => {
            viewport.update(cx, |v, cx| v.say(i18n::t("tool.pressPull.leftOut"), cx))
        }
        Ok(()) => {}
    }
}

/// The pick a target row takes.
fn target_of(field: &'static str, kind: model::TargetKind) -> Target {
    let kind = match kind {
        model::TargetKind::Edge => PickKind::Edge,
        model::TargetKind::Face => PickKind::Face,
        model::TargetKind::Body => PickKind::Body,
        model::TargetKind::Area => PickKind::Area,
        model::TargetKind::Point => PickKind::Point,
    };
    let single = matches!(
        field,
        "face"
            | "body"
            | "profile"
            | "upTo"
            | "target"
            | "ground"
            | "startFace"
            | "upToFace"
            | "upToFace2"
            | "axisEdge"
            | "first"
            | "second"
            | "from"
            | "to"
    );
    Target { field, kind, many: !single }
}

pub(super) fn prompt(arm: &Target) -> String {
    tr!("tool.target.click", many = if arm.many { "yes" } else { "no" }, kind = tools::run::noun(arm.kind, false))
}

pub(super) fn forget_committing() {
    COMMITTING.set(None);
}

/// The scroll of the running tool's rows, a fresh one for each run.
#[derive(Default)]
pub(super) struct Rows(RefCell<(String, ScrollHandle)>);

impl Rows {
    pub fn of(&self, tool: &str) -> ScrollHandle {
        let mut held = self.0.borrow_mut();
        if held.0 != tool {
            *held = (tool.to_string(), ScrollHandle::new());
        }
        held.1.clone()
    }

    fn forget(&self) {
        self.0.take();
    }
}

impl Shell {
    /// Selects the step a toolbox tool added once its run is over, and forgets a cancelled one.
    pub(super) fn select_committed(&mut self, cx: &App) {
        let Some(id) = COMMITTING.with_borrow(Clone::clone) else { return };
        let v = self.viewport.read(cx);
        if v.running().is_some_and(|r| r.feature == id) || v.freeform_step() == Some(id.as_str()) {
            return;
        }
        COMMITTING.set(None);
        if v.doc().is_some_and(|d| tools::feature(d, &id).is_some()) {
            self.pick_opened(id, cx);
        }
    }

    pub(super) fn tool_feature(&self, cx: &App) -> Option<String> {
        let v = self.viewport.read(cx);
        v.running().map(|s| s.feature.clone()).or_else(|| v.freeform_step().map(str::to_string))
    }

    /// A click on a Target row: arms it in the running tool, or starts picking it again for the feature.
    pub(super) fn target_click(&mut self, id: &str, label: &str, cx: &mut Context<Self>) {
        let Some(doc) = self.source.as_ref() else { return };
        let Some((field, kind)) = model::target_field(doc, id, label) else { return };
        let target = target_of(field, kind);
        let name = crate::timeline::labels::name_of(doc, id);
        let id = id.to_string();
        self.viewport.update(cx, |v, cx| {
            if v.running().is_some_and(|s| s.feature != id) {
                return v.say(i18n::t("geometry.browser.finishTool"), cx);
            }
            let armed = v.running().and_then(|s| s.arm).is_some_and(|a| a.field == field);
            if v.running().is_none() {
                let title = tr!("sketch.name.of", label = i18n::t(label), subject = name);
                let words = title.clone();
                if let Err(why) = v.begin_tool(title, words, id.clone(), Vec::new(), |_| Ok(()), cx) {
                    return v.say(why, cx);
                }
            }
            v.set_arm((!armed).then_some(target), cx);
        });
    }

    /// A row clicked while a sketch waits for its plane, true when it took the click. The second click of a double
    /// click goes with the first, which started the sketch.
    pub(super) fn sketch_takes(&mut self, pick: Option<&Pick>, clicks: usize, cx: &mut Context<Self>) -> bool {
        if clicks >= 2 && std::mem::take(&mut self.sketch_from_row) {
            return true;
        }
        let took = self.viewport.update(cx, |v, cx| v.sketch_take_row(pick, cx));
        self.sketch_from_row = took && !self.viewport.read(cx).picking_plane();
        if self.sketch_from_row {
            self.view_pressed(cx);
        }
        took
    }

    /// The items browser's bodies, sketches and planes as the view's selection.
    pub(super) fn picks_from_items(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.source.as_ref() else { return };
        if self.viewport.read(cx).freeform_step().is_some() {
            return;
        }
        let picks = item_picks(doc, &self.items.selection.keys);
        if self.viewport.update(cx, |v, cx| v.section_take_row(picks.last(), cx)) {
            return;
        }
        if self.viewport.update(cx, |v, cx| v.mechanism_take_row(picks.last(), cx)) {
            return;
        }
        settle_ambient(&self.viewport, None, cx);
        self.viewport.update(cx, |v, cx| {
            if v.running().is_none() {
                v.set_selection(picks, cx);
            }
        });
    }

    /// A Target row, which a click arms for picking, lit while armed.
    pub(super) fn target_row(
        &self,
        t: &Theme,
        id: &str,
        label: &'static str,
        line: Div,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let v = self.viewport.read(cx);
        let armed = v.running().filter(|s| s.feature == id).and_then(|s| s.arm).map(|a| a.field);
        let on = armed.is_some_and(|field| {
            self.source.as_ref().is_some_and(|d| model::target_field(d, id, label).is_some_and(|(f, _)| f == field))
        });
        let id = id.to_string();
        div()
            .id(ElementId::Name(format!("target:{id}:{label}").into()))
            .mx(px(-S_2))
            .px(px(S_2))
            .py(px(S_1))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border_1()
            .border_color(if on { t.accent } else { t.line })
            .when(on, |d| d.bg(t.accent_wash))
            .cursor_pointer()
            .child(line)
            .on_click(cx.listener(move |this, _, _, cx| this.target_click(&id, label, cx)))
            .into_any_element()
    }

    pub(super) fn tool_card(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = self.viewport.read(cx);
        if let Some(view) = v.mirror_view() {
            return Some(self.mirror_panel(t, view, cx));
        }
        if let Some(m) = v.mechanism_view() {
            return Some(self.mechanism_panel(t, m, cx));
        }
        if let Some(f) = v.freeform_view() {
            return Some(self.freeform_panel(t, f, window, cx));
        }
        if let Some(m) = v.blend_members() {
            let rows = self.beside_popup(cx).filter(|_| tool_float::shown() && !m.rows.is_empty())?;
            return Some(self.blend_panel(t, m, &rows, window, cx));
        }
        let Some(s) = v.running() else {
            self.tool_rows.forget();
            return None;
        };
        let popup = self.runs_a_popup(cx);
        let beside = if popup { Some(self.beside_popup(cx).filter(|_| tool_float::shown())?) } else { None };
        let folded = tool_float::folded();
        let (title, feature, arm) = (s.title.clone(), s.feature.clone(), s.arm);
        let missing = v.doc().and_then(|d| s.missing(d));
        let (listed, has, typing) = (v.target_rows(), v.holds_targets(), v.curve_picking());
        let range = v.motion_range();
        let all = || self.source.as_ref().map(|d| self.tool_rows(d, &feature, cx)).unwrap_or_default();
        let rows = beside.unwrap_or_else(all);
        let centre = rows.iter().position(super::hole_offset::ends);
        let mut rows: Vec<AnyElement> = rows.iter().map(|r| self.row(t, &feature, r, window, cx)).collect();
        let button = |label: &'static str, glyph: Option<&'static str>, primary: bool| {
            let (rest, lit) = match primary {
                true => (t.accent, t.accent_hot),
                false => (t.field_bg, crate::motion::layer(t.hover_wash, t.field_bg)),
            };
            let el = text(t, FS_SMALL)
                .id(ElementId::Name(format!("tool:{label}").into()))
                .h(px(compact::press(28.)))
                .px(px(S_3))
                .flex()
                .items_center()
                .gap(px(S_1))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .font_weight(W_SEMIBOLD)
                .cursor_pointer()
                .map(|d| match primary {
                    true => d.text_color(t.on_accent),
                    false => d.border_1().border_color(t.control_edge).text_color(t.text),
                })
                .children(glyph.map(|g| crate::ui::icon(g, 14., if primary { t.on_accent } else { t.text })))
                .child(i18n::t(label));
            hover_bg(ElementId::Name(format!("tool-bg:{label}").into()), el, rest, lit)
        };
        if let Some(i) = centre {
            let el = button("field.option.centre", Some("faceCenter"), false)
                .debug_selector(|| "hole-centre".into())
                .tooltip(crate::ui::tooltip::text(i18n::t("tool.hole.centre")))
                .on_click(cx.listener(|this, _, window, cx| this.centre_hole(window, cx)));
            rows.insert(i + 1, div().flex().justify_end().child(el).into_any_element());
        }
        rows.extend(range.map(|r| self.range_section(t, &r, cx)));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(title.clone()))
            .children(super::tool_chrome::esc_note(t, cx));
        let typed = typing.then(|| {
            button("tool.curve.add", Some("plus"), false)
                .debug_selector(|| "curve-add-point".into())
                .tooltip(crate::ui::tooltip::text(i18n::t("tool.curve.typed")))
                .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.curve_add_typed(cx))))
        });
        let picking = arm.as_ref().filter(|_| !popup || listed.is_some()).map(|a| {
            // The pick's line is in the prompt pill, the card keeps what acts on the picks.
            let key = SharedString::from(format!("tool-prompt:{}", prompt(a)));
            let head = div().flex().flex_wrap().items_center().justify_end().gap(px(S_1)).children(typed).child(
                div().flex_none().flex().items_center().gap(px(S_1)).child(self.clear_all(t, has, cx)).when(
                    a.many,
                    |d| {
                        d.child(button("common.done", Some("check"), false).on_click(cx.listener(|this, _, _, cx| {
                            this.viewport.update(cx, |v, cx| v.set_arm(None, cx));
                        })))
                    },
                ),
            );
            // Note: capped and scrolled on its own, a face set on an imported mesh runs to dozens.
            let list = listed.filter(|_| !folded).map(|rows| {
                let list = div().id("tool-pick-scroll").child(self.target_list(t, rows, cx));
                // On a phone it is part of the one list that scrolls.
                if compact::on() {
                    list
                } else {
                    list.max_h(px(160.)).overflow_y_scroll()
                }
            });
            prompt_in(key, div().flex().flex_col().gap(px(S_2)).child(head).children(list))
        });
        let foot = div()
            .flex()
            .justify_end()
            .gap(px(S_2))
            .child(button("common.cancel", None, false).on_click(cx.listener(|this, _, _, cx| {
                this.viewport.update(cx, |v, cx| v.finish(false, cx));
            })))
            .child(
                button("common.ok", Some("check"), true)
                    .debug_selector(|| "tool-card-ok".into())
                    .when(missing.is_some(), |d| d.opacity(0.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| v.finish(true, cx));
                    })),
            );
        // Keep the title and confirmation buttons in reach while long lists scroll.
        let cap = (super::layout::window_h(window) * 0.46).min(px(360.));
        // The padding keeps the target rows' outset borders inside the scroll clip, the margin cancels it.
        let phone = compact::on();
        let (picking, picked) = if phone && !folded { (None, picking) } else { (picking, None) };
        let scroll = self.tool_rows.of(&format!("{title}:{feature}"));
        let rows = ((!rows.is_empty() || picked.is_some()) && !folded).then(|| {
            let rows = div()
                .id("tool-rows")
                .debug_selector(|| "tool-rows".into())
                .flex()
                .flex_col()
                .gap(px(S_2))
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .mx(px(-S_2))
                .px(px(S_2))
                .children(picked)
                .children(rows);
            reach::pane(&scroll, rows)
        });
        let card = chip(t)
            .id("tool-card")
            .debug_selector(|| "tool-card".into())
            .w(px(crate::ui::compact::card_w(super::items::WIDTH)))
            .map(super::sheets::squeezed)
            .when(!phone, |d| d.max_h(cap))
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(self.tool_header(t, head))
            .children(picking)
            .children(rows)
            // With a value popup up its tick and cross end the tool.
            .when(!phone && !popup, |d| d.child(foot));
        Some(pop_in(SharedString::from(format!("tool-card-in:{title}")), card).into_any_element())
    }
}

/// Lights plane `id` under the pointer on its row while a sketch waits for its plane.
pub(super) fn row_light(viewport: &Entity<Viewport>, id: &str) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let (viewport, id) = (viewport.clone(), id.to_string());
    move |on, _, cx| viewport.update(cx, |v, cx| v.sketch_row_hover(&id, *on, cx))
}

/// `b:` and `o:` keys map by prefix alone, the rest look their feature's type up.
pub(super) fn item_picks(doc: &fundacad_client::Doc, keys: &[String]) -> Vec<Pick> {
    let ty = |id: &str| {
        doc.get("features")
            .and_then(|f| f.as_array())
            .and_then(|fs| fs.iter().find(|f| f.get("id").and_then(|v| v.as_str()) == Some(id)))
            .and_then(|f| f.get("type").and_then(|t| t.as_str()).map(str::to_string))
    };
    keys.iter()
        .filter_map(|k| {
            let (prefix, id) = k.split_once(':')?;
            match prefix {
                "b" => Some(Pick::Body { body: id.into() }),
                "o" => Some(Pick::Plane { id: id.into() }),
                _ => match ty(id).as_deref() {
                    Some("datumPlane") => Some(Pick::Plane { id: id.into() }),
                    Some("sketch") => Some(Pick::Sketch { feature: id.into() }),
                    _ => None,
                },
            }
        })
        .collect()
}
