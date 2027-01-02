//! The viewport's side of a running tool, tools::run's edits applied to the open document and its targets lit.

use std::sync::Arc;

use gpui::*;

use super::resolve::resolve;
use super::Viewport;
use crate::i18n::{self, tr};
use crate::items;
use crate::selection::{Pick, PickKind};
use crate::tools::{self, Target};

pub use crate::tools::run::Run as ToolRun;

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session_flow_tests.rs"]
mod flow_tests;

/// FundaCAD 1's labelFor: a body by its name, a face or an edge by its body, and an entry this build cannot place
/// marked rather than hidden, or a set of four shown as three would lose one on the next OK.
pub(super) fn row_label(
    entry: &serde_json::Value,
    found: Option<&Pick>,
    body: impl Fn(&str) -> String,
) -> (String, bool) {
    match (found, entry.as_str()) {
        (found, Some(id)) => (body(id), found.is_some()),
        (Some(Pick::Body { body: id }), _) => (body(id), true),
        (Some(p @ (Pick::Face { .. } | Pick::Edge { .. })), _) => {
            let what = match p {
                Pick::Face { .. } => i18n::t("tool.target.face"),
                _ => i18n::t("viewport.edgeFallback"),
            };
            (tr!("tool.target.ofBody", what = what, body = body(p.body().unwrap_or_default())), true)
        }
        (Some(p), _) => (p.kind().words(1), true),
        (None, _) => {
            let edge = entry.get("kind").and_then(|k| k.as_str()) == Some("edge");
            (tr!("tool.target.notOnBuild", kind = if edge { "edge" } else { "face" }), false)
        }
    }
}

/// A Move that moved nothing and scaled nothing finishes as Cancel when it is ambient or this run added it, as FC1
/// wrote nothing then.
pub(super) fn finish_ok(ok: bool, ambient: bool, added: bool, still: bool, companion: bool) -> bool {
    ok && !((ambient || added) && still && !companion)
}

fn unscaled(f: &serde_json::Value) -> bool {
    f.get("scale").and_then(serde_json::Value::as_f64).is_none_or(|s| (s - 1.0).abs() <= 1e-9)
}

/// Whether a tool opening `after` from `before` only added a Move that moves and scales nothing, which builds the
/// same bodies, so the engine first builds it with the edit that moves them.
pub(super) fn opens_still(before: &tools::Doc, after: &tools::Doc, feature: &str) -> bool {
    let count = |d: &tools::Doc| d.get("features").and_then(serde_json::Value::as_array).map_or(0, Vec::len);
    let Some(f) = tools::feature(after, feature) else { return false };
    count(after) == count(before) + 1
        && tools::feature(before, feature).is_none()
        && super::move_preview::previews(f)
        && super::gizmo::still_move(f)
        && unscaled(f)
}

pub(super) fn click_settles(run: Option<&ToolRun>) -> bool {
    run.is_some_and(|r| r.ambient)
}

/// What a double click on the History step `id` does while the edit of `editing` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepOpen {
    Open,
    EndThenOpen,
    AlreadyOpen,
}

pub(super) fn step_open(id: &str, editing: Option<&str>) -> StepOpen {
    match editing {
        None => StepOpen::Open,
        Some(e) if e == id => StepOpen::AlreadyOpen,
        Some(_) => StepOpen::EndThenOpen,
    }
}

impl Viewport {
    pub fn running(&self) -> Option<&ToolRun> {
        self.tool.as_ref()
    }

    /// The step whose edit runs: a blend on the handle or opened from History, a tool, or the open sketch.
    pub fn editing_step(&self) -> Option<&str> {
        self.blend_editing()
            .or_else(|| self.tool.as_ref().map(|t| t.feature.as_str()))
            .or_else(|| self.sketch.as_ref().map(|e| e.feature.as_str()))
            .or_else(|| self.freeform_step())
    }

    /// Ends the running edit as Enter would, so History can open another step: the blend's box and a tool commit,
    /// one that has changed nothing writes nothing, a tool still missing a target is cancelled, a sketch finishes.
    /// False while the edit stays, as when its value waits on the engine or was refused, which the status says.
    pub fn end_editing(&mut self, cx: &mut Context<Self>) -> bool {
        self.blend_away(cx);
        self.blend_settle();
        if self.blend_editing().is_some() {
            return false;
        }
        if self.tool.is_some() {
            let missing = self.tool.as_ref().zip(self.doc()).is_some_and(|(t, d)| t.missing(d).is_some());
            let ok = !missing && !self.zero_depth();
            if !ok {
                self.keep_lent();
            }
            self.finish(ok, cx);
            if self.tool.is_some() {
                return false;
            }
        }
        if self.sketch.is_some() {
            self.finish_sketch(cx);
        }
        self.freeform_finish(cx);
        self.editing_step().is_none()
    }

    /// Hands the selection to the running tool, for a cancel to put back.
    pub fn lend_selection(&mut self, cx: &mut Context<Self>) {
        let picks = self.picking.selection.picks.clone();
        if let Some(t) = self.tool.as_mut() {
            t.lent = picks;
        }
        self.clear_selection(cx);
    }

    /// Another step opens next, so a cancel of this one leaves the selection alone.
    pub(super) fn keep_lent(&mut self) {
        if let Some(t) = self.tool.as_mut() {
            t.lent.clear();
        }
    }

    pub fn mark_ambient(&mut self, on: bool) {
        if let Some(t) = self.tool.as_mut() {
            t.ambient = on;
        }
    }

    /// Whether the running tool is ambient, this run added its feature, that is a still move, and a scale companion was
    /// written.
    fn unmoved_facts(&self) -> (bool, bool, bool, bool) {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return (false, false, false, false) };
        let added = tools::feature(&tool.before, &tool.feature).is_none();
        let still = tools::feature(doc, &tool.feature).is_some_and(|f| super::gizmo::still_move(f) && unscaled(f));
        let companion = super::gizmo::parts::companion(doc, &tool.before, &tool.feature).is_some();
        (tool.ambient, added, still, companion)
    }

    pub fn pin_operation(&mut self) {
        if let Some(t) = self.tool.as_mut() {
            t.pinned = true;
        }
        if let Some(s) = self.session.as_mut() {
            s.signed = None;
        }
    }

    /// The bodies the latest build made, hidden ones included.
    pub fn body_count(&self) -> usize {
        self.built.len()
    }

    pub(super) fn arm(&self) -> Option<Target> {
        self.tool.as_ref()?.arm
    }

    pub(super) fn arm_takes_plane(&self) -> bool {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return false };
        tool.arm.is_some_and(|a| tools::build::takes_plane(doc, &tool.feature, a.field))
    }

    /// Starts a tool on `feature` after `f` edits the document, which may add it. Refused while another runs.
    pub fn begin_tool(
        &mut self,
        title: String,
        label: String,
        feature: String,
        need: Vec<Target>,
        f: impl Fn(&mut tools::Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.tool.is_some() {
            return Err(i18n::t("ctx.busy"));
        }
        if self.push.is_some() {
            return Err(i18n::t("viewport.pushing"));
        }
        if self.sketching() {
            return Err(i18n::t("geometry.browser.finishSketch"));
        }
        if self.freeform.is_some() {
            return Err(i18n::t("freeform.busy"));
        }
        self.blend_before_step(cx);
        let failing = self.failing();
        let session = self.session.as_mut().ok_or_else(|| i18n::t("files.openDocumentFirst"))?;
        let before = session.doc.clone();
        let mut opened = before.clone();
        f(&mut opened)?;
        let added = tools::feature(&before, &feature).is_none();
        let step = tools::feature(&opened, &feature);
        let kind = step.and_then(|f| f["type"].as_str()).unwrap_or("step");
        let mut run = ToolRun::new(before, title, label, feature, need);
        if added && kind == "thicken" && step.is_some_and(|f| tools::empty(f, "faces")) {
            // With no faces the engine thickens the active body. Arm in the same edit so the join cannot learn its id.
            let mut rolled = opened.clone();
            run.set_arm(&mut rolled, run.need.iter().copied().find(|t| t.field == "faces"));
            session.edit(move |d| {
                d.clone_from(&rolled);
                Ok(())
            })?;
        } else {
            session.edit_as(f, opens_still(&run.before, &opened, &run.feature))?;
        }
        session.signed = tools::build::SignedOp::for_run(&run.before, &opened, &run.feature);
        self.win.changes += 1;
        self.undo.close();
        self.before_model = added.then(|| self.built.clone());
        crate::diag::trail::tool(kind, if added { "started" } else { "reopened" });
        run.broken = self.step_refusal(&run.feature).is_some();
        run.failing = failing;
        run.moved = tools::feature(&opened, &run.feature).filter(|f| tools::sketch_move::carries(f)).and_then(|f| {
            let bodies = (!tools::sketch_move::alone(f)).then(|| tools::sources_extent(f, &self.shown_bodies()));
            tools::sketch_move::Moved::of(&run.before, f, bodies.flatten()).map(Arc::new)
        });
        self.tool = Some(run);
        self.win.runs += 1;
        self.end_pick_run();
        self.end_plane_pick();
        self.gizmo_reset();
        self.blend_handle_reset();
        self.blend_ghosts_rescan();
        self.blend_seed_chains(cx);
        self.blend_seed_faces(cx);
        cx.notify();
        Ok(())
    }

    /// Opens a step `tools::build::reopen` knows in its own tool again, with its handles and picks.
    pub fn open_tool_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc().filter(|d| super::canvas_open::openable(d, id)) else { return false };
        let Some(f) = tools::feature(doc, id) else { return false };
        let Some((title, need, arm)) = tools::build::reopen(f) else { return false };
        // What a parameter drives stays with the value rows. A datum and an extrude's taper lock the one handle.
        let driven = crate::inspector::driven_fields(doc, id);
        let is = |k: &str| driven.iter().any(|d| d == k);
        let held = match f["type"].as_str() {
            Some("extrude") => is("distance"),
            Some("revolve") => is("angle") || is("pitch"),
            Some("hole" | "emboss") => !driven.is_empty(),
            Some("datumPlane") => ["offset", "tiltX", "tiltY", "spin"].iter().all(|k| is(k)),
            _ => false,
        };
        if held {
            return false;
        }
        let label = tr!("step.label.editStep", step = crate::timeline::labels::name_of(doc, id));
        if let Err(why) = self.begin_tool(i18n::t(title), label, id.to_owned(), need, |_| Ok(()), cx) {
            self.say(why, cx);
            return false;
        }
        self.lend_selection(cx);
        self.set_arm(arm, cx);
        true
    }

    /// Whether the running tool is a push or an extrude by a plain distance that is still zero, which builds nothing.
    fn zero_depth(&self) -> bool {
        self.plain_depth().is_some_and(|d| d.abs() < 1e-3)
    }

    /// The step this run added when its depth is still zero, or could have been in the build of `revision`. It has no
    /// error to show for that until a drag or OK leaves it so.
    pub(super) fn depth_pending(&self, revision: u64) -> Option<String> {
        self.plain_depth()?;
        let (tool, session) = (self.tool.as_ref()?, self.session.as_ref()?);
        let added = tools::feature(&tool.before, &tool.feature).is_none();
        let held = self.gizmo_dragging() || self.radial_held();
        let pending = match self.zero_depth() {
            true => held || !tool.let_go,
            false => revision < session.sent,
        };
        (added && pending).then(|| tool.feature.clone())
    }

    pub(super) fn depth_hush(&mut self, revision: u64, message: String) {
        if let Some(tool) = &mut self.tool {
            tool.hushed = Some((revision, message));
        }
    }

    /// The person left the depth at zero, so the step says what is wrong with it.
    pub(super) fn depth_let_go(&mut self, cx: &mut Context<Self>) {
        if !self.zero_depth() {
            return;
        }
        let (Some(tool), Some(session)) = (self.tool.as_mut(), self.session.as_ref()) else { return };
        tool.let_go = true;
        let hushed = tool.hushed.take().filter(|(revision, _)| *revision >= session.sent);
        if let Some(((_, message), id)) = hushed.zip(Some(tool.feature.clone())) {
            self.issue_failed(&id, &message);
            self.show_failure(&message);
        }
        cx.notify();
    }

    /// The document without the step the running tool added while that has no depth, which would not build on reopening.
    /// None too once another step refers to it, which would lose what it names.
    pub fn without_empty_depth(&self) -> Option<tools::Doc> {
        let (tool, doc) = (self.tool.as_ref().filter(|_| self.zero_depth())?, self.doc()?);
        let gone = std::slice::from_ref(&tool.feature);
        let added = tools::feature(&tool.before, &tool.feature).is_none();
        if !added || !crate::timeline::deps::dependents(doc, gone).is_empty() {
            return None;
        }
        let mut kept = tool.for_save(doc).unwrap_or_else(|| doc.clone());
        crate::timeline::ops::delete(&mut kept, gone).ok()?;
        Some(kept)
    }

    fn plain_depth(&self) -> Option<f64> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        let f = tools::feature(doc, &tool.feature)?;
        let plain = match f["type"].as_str() {
            Some("extrude") => f["endType"].as_str().is_none_or(|e| e == "distance"),
            Some("press-pull") => ["upTo", "upToPlane", "upToPoint"].iter().all(|k| f[*k].is_null()),
            _ => false,
        };
        f["distance"].as_f64().filter(|_| plain && tool.missing(doc).is_none())
    }

    /// Runs `f` on the tool and a copy of the document, and sends the copy on when it changed.
    pub(super) fn run_edit<R>(
        &mut self,
        f: impl FnOnce(&mut ToolRun, &mut tools::Doc) -> R,
        cx: &mut Context<Self>,
    ) -> Option<R> {
        self.drop_hint();
        let (tool, session) = (self.tool.as_mut()?, self.session.as_mut()?);
        let mut doc = session.doc.clone();
        let armed = tool.arm.is_some();
        let out = f(tool, &mut doc);
        if armed && tool.arm.is_none() && self.before_model.is_none() {
            self.before_model = Some(self.built.clone());
        }
        super::mirror::preview(tool, &mut doc);
        tool.follow_curve(&mut doc);
        if let Some(m) = &tool.moved {
            m.apply(&mut doc);
        }
        if doc != session.doc {
            match session.edit(move |d| {
                d.clone_from(&doc);
                Ok(())
            }) {
                Ok(Some(_)) => self.win.changes += 1,
                Ok(None) => {}
                Err(e) => self.refuse(e, cx),
            }
        }
        self.picking.revision += 1;
        self.blend_ghosts_rescan();
        cx.notify();
        Some(out)
    }

    pub fn set_arm(&mut self, arm: Option<Target>, cx: &mut Context<Self>) {
        if arm.is_some() {
            self.set_follow_held(false);
        }
        self.drop_held(cx);
        self.run_edit(|r, d| r.set_arm(d, arm), cx);
    }

    /// `arm`, unless the running feature already has what its field needs, as a blend seeded from a selected face does.
    pub fn unfilled(&self, arm: Option<Target>) -> Option<Target> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        arm.filter(|t| tools::feature(doc, &tool.feature).is_none_or(|f| tools::wanting(f, t.field)))
    }

    /// Arms a pick the tool can do without, see `Run::offer`.
    pub fn offer_arm(&mut self, arm: Target, cx: &mut Context<Self>) {
        self.run_edit(|r, d| r.offer(d, arm), cx);
    }

    pub(super) fn settle_tool(&mut self, cx: &mut Context<Self>) {
        if self.tool.as_ref().is_some_and(|t| t.arm.is_some()) {
            self.run_edit(|r, d| r.settle(d), cx);
        }
    }

    /// A plane or axis click, which `tools::place` turns into the field's value.
    fn place_target(&mut self, arm: Target, pick: Pick, cx: &mut Context<Self>) {
        let line = match &pick {
            Pick::Edge { body, edge, .. } => {
                self.scene.body_index(body).and_then(|b| self.picking.lines().get(b)?.get(*edge as usize).cloned())
            }
            _ => None,
        };
        let done = self.run_edit(
            |r, d| {
                let value = tools::place(d, &r.feature, arm.field, &pick, line.as_deref())?;
                r.pick(d, value, None)
            },
            cx,
        );
        if let Some(Err(why)) = done {
            self.say(why, cx);
        }
    }

    /// Takes `pick` into the armed target, or out again when held. `single` keeps a blend's edge pick from taking
    /// the edge's tangent chain along.
    pub(super) fn pick_target(&mut self, pick: Pick, single: bool, cx: &mut Context<Self>) {
        self.drop_held(cx);
        if let Some(lost) = self.tool.as_ref().and_then(super::repick::waits).cloned() {
            return self.repick_with(&lost, &pick, cx);
        }
        if self.datum_take(&pick, cx) {
            return;
        }
        if let Some(arm) = self.arm().filter(tools::places) {
            return self.place_target(arm, pick, cx);
        }
        if self.bridge_picking() {
            return self.bridge_row(&pick, cx);
        }
        if let (Pick::Sketch { feature }, true) = (&pick, self.picks_path()) {
            if let Some(Err(why)) = self.run_edit(|r, d| tools::along::follow(r, d, feature), cx) {
                self.say(why, cx);
            }
            return;
        }
        let Some((tool, arm)) = self.tool.as_ref().and_then(|t| Some((t, t.arm?))) else { return };
        let cutting = arm == tools::cutters::CUTTERS || tools::curve::crosses(arm.field);
        let value = if cutting { tools::cutters::entry(&pick) } else { tools::entry(&pick) };
        let Some(value) = value else { return };
        // The pushed face is clicked anywhere on it, not only at the point its selector holds.
        let pushed = arm == tools::build::UP_TO
            && self.doc().is_some_and(|d| {
                let faces = tools::entries(d, &tool.feature, "face");
                faces
                    .iter()
                    .any(|e| resolve(&self.scene, self.picking.lines(), e).is_some_and(|p| self.same_face(&p, &pick)))
            });
        if pushed {
            return self.say(i18n::t("tool.pressPull.stopSelf"), cx);
        }
        let had = self.doc().and_then(|d| {
            // Moving an emboss anchor on its current face replaces the point.
            // Treating the same face as a toggle would remove the target.
            if arm.field == "face" && tools::feature(d, &tool.feature)?["type"] == "emboss" {
                return None;
            }
            let held = tools::entries(d, &tool.feature, arm.field);
            if let (PickKind::Point, Pick::Face { point, .. }) = (arm.kind, &pick) {
                let reach = self.hole_reach(tools::feature(d, &tool.feature)?);
                return tools::build::point_near(&held, *point, reach);
            }
            held.into_iter().find(|e| {
                resolve(&self.scene, self.picking.lines(), e).is_some_and(|p| self.same_face(&p, &pick))
                    || self.holds_area(&tool.feature, e, &pick)
            })
        });
        let chain = self.blend_pick_chain(&pick, had.as_ref(), single);
        let field = arm.field;
        let picked = pick.clone();
        let threading = field == "face"
            && self.doc().and_then(|d| tools::feature(d, &tool.feature)).is_some_and(|f| f["type"] == "thread");
        let curved = matches!(pick, Pick::Face { .. }) && !self.flat_face(&pick);
        let round = threading.then(|| self.round_face(&pick)).flatten();
        let patches = self.patch_entries(&pick, had.as_ref());
        let edit = |r: &mut ToolRun, d: &mut tools::Doc| {
            let feature = r.feature.clone();
            if had.is_none() {
                tools::build::fits(d, &feature, field, &picked)?;
                if threading && round.is_none() {
                    return Err(i18n::t("tool.thread.notRoundEsc"));
                }
            }
            let had_none = super::blend_tool::no_edges(r, d);
            let first_face = super::push_faces::awaits_first(r, d);
            r.pick(d, value.clone(), had.clone())?;
            for p in &patches {
                r.pick(d, p.clone(), had.is_some().then(|| p.clone()))?;
            }
            if had.is_none() {
                if cutting {
                    tools::cutters::first_picked(r, d);
                }
                tools::build::after_pick(d, &feature, field, &picked);
                let f = tools::value_mut(d, &feature)?;
                tools::datum::touch(f, curved);
                if field == "face" && !curved {
                    tools::build::track_hole_face(f, &picked);
                }
                if threading {
                    tools::thread::picked(d, &feature, round.as_ref())?;
                }
            }
            if let Some(c) = &chain {
                c.apply(r, d)?;
            }
            super::blend_tool::first_edge_picked(r, d, had_none);
            if first_face {
                super::push_faces::first_face_picked(r, d, &picked);
            }
            Ok(())
        };
        match self.run_edit(edit, cx) {
            Some(Err(why)) => self.say(why, cx),
            Some(Ok(())) => {
                if let Some(c) = &chain {
                    self.picking.ghosts.note(c);
                }
                self.joint_picked(cx);
            }
            None => {}
        }
    }

    /// Whether a click names what a Path Pattern or a Pipe follows.
    pub(super) fn picks_path(&self) -> bool {
        let (Some(run), Some(doc)) = (self.running(), self.doc()) else { return false };
        run.arm == Some(tools::along::ALONG) && tools::feature(doc, &run.feature).is_some_and(tools::along::is)
    }

    /// The sketch or the curve in space whose line is under the cursor, as a path is clicked.
    pub(super) fn path_pick(&self, position: gpui::Point<gpui::Pixels>) -> Option<Pick> {
        self.curve_under(position).or_else(|| self.sketch_curve_pick(position))
    }

    /// What the armed list takes or gives back with `pick` besides its own entry, as its face may be stored in several
    /// patches: every other entry on it when `had` leaves, and the other patches for a Thicken, which grows each alone.
    fn patch_entries(&self, pick: &Pick, had: Option<&serde_json::Value>) -> Vec<serde_json::Value> {
        let run =
            self.tool.as_ref().zip(self.doc()).and_then(|(t, d)| Some((t.arm?, tools::feature(d, &t.feature)?, d)));
        let Some((arm, f, d)) = run.filter(|(a, ..)| a.many && a.kind == PickKind::Face) else { return Vec::new() };
        match had {
            None if f["type"] == "thicken" => self.other_patches(pick).iter().filter_map(Pick::selector).collect(),
            None => Vec::new(),
            Some(had) => {
                let on = |e: &serde_json::Value| {
                    resolve(&self.scene, self.picking.lines(), e).is_some_and(|p| self.same_face(&p, pick))
                };
                let held = tools::entries(d, f["id"].as_str().unwrap_or_default(), arm.field);
                held.into_iter().filter(|e| e != had && on(e)).collect()
            }
        }
    }

    pub fn clear_target(&mut self, cx: &mut Context<Self>) {
        self.drop_held(cx);
        if let Some(Err(why)) = self.run_edit(|r, d| r.clear(d), cx) {
            self.say(why, cx);
        }
    }

    /// OK records what the tool did as one undo step, Cancel puts the document back. OK waits for the needed targets,
    /// and for a depth.
    pub fn finish(&mut self, ok: bool, cx: &mut Context<Self>) {
        if ok && self.zero_depth() {
            self.depth_let_go(cx);
            return;
        }
        if ok && self.holds_refused(cx) || self.holds_ahead(ok, cx) {
            return;
        }
        self.hook_finishing(cx);
        self.move_preview_release(ok, cx);
        self.reach = None;
        let ok = self.move_keep_entered(ok) && !self.blend_handle_at_origin();
        let (ambient, added, still, companion) = self.unmoved_facts();
        let ok = finish_ok(ok, ambient, added, still, companion) && self.drive_unedited().is_none();
        let mut unproved = None;
        let mut left = None;
        match self.run_edit(|r, d| r.finish(d, ok), cx) {
            None => return,
            Some(Err(why)) => return self.say(why, cx),
            Some(Ok(Some((before, label)))) => {
                unproved = self.unproved_key();
                left = self.running().and_then(|t| t.moved.as_ref()?.left_behind());
                self.undo.record(before, unproved.clone(), Some(label));
            }
            Some(Ok(None)) => {}
        }
        let run = self.tool.take();
        crate::diag::trail::tool("run", if ok { "kept" } else { "canceled" });
        let lent = run.as_ref().filter(|_| !ok).map(|t| t.lent.clone()).unwrap_or_default();
        let revision = self.session.as_ref().map_or(0, |s| s.sent);
        let committed = run.zip(unproved).map(|(run, key)| super::refusal::Unproved { run, revision, key });
        self.unproved = committed.or(self.unproved.take());
        self.before_model = None;
        self.drive = None;
        if let Some(s) = self.session.as_mut() {
            s.signed = None;
        }
        if let Some(key) = left {
            self.say(i18n::t(key), cx);
        }
        self.blend_handle_reset();
        self.move_forget_entered();
        self.picking.ghosts = Default::default();
        self.hover = None;
        self.drop_held(cx);
        self.adopt_import_colors();
        self.show_built();
        if !lent.is_empty() && self.picking.selection.picks.is_empty() {
            self.set_selection(lent, cx);
        }
        cx.notify();
    }

    /// The targets of the running feature on the current build, to light while picking: the armed field's and the
    /// needed ones already filled.
    pub(super) fn arm_picks(&self) -> Vec<Pick> {
        if self.mechanism_picking() {
            return self.mechanism_picks();
        }
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return Vec::new() };
        let Some(arm) = tool.arm else { return Vec::new() };
        let mut fields: Vec<&str> = tool.need.iter().map(|t| t.field).collect();
        if !fields.contains(&arm.field) {
            fields.push(arm.field);
        }
        fields
            .into_iter()
            .flat_map(|f| tools::entries(doc, &tool.feature, f))
            .filter_map(|e| resolve(&self.scene, self.picking.lines(), tools::joint::face_of(&e)))
            .collect()
    }

    /// FundaCAD 1's target editor rows: what the armed field holds, one row each, and whether this build shows it.
    /// None for a field of sketch areas, points or planes, which the editor never listed.
    pub fn target_rows(&self) -> Option<Vec<(String, bool)>> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        if let Some(f) = tools::feature(doc, &tool.feature).filter(|_| self.curve_picking()) {
            let row = |(i, p): (usize, &serde_json::Value)| {
                let key = if tools::curve::follows(p) { "tool.curve.follows" } else { "stress.results.point" };
                (tr!(key, i = i + 1), true)
            };
            return Some(tools::curve::points(f).iter().enumerate().map(row).collect());
        }
        let arm = tool.arm.filter(|a| matches!(a.kind, PickKind::Body | PickKind::Face | PickKind::Edge))?;
        let refs: Vec<items::BodyRef> = self.built.iter().map(|b| items::BodyRef::of(b)).collect();
        let names = items::body_labels(&refs, |id| items::user_body_name(doc, id));
        let body = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_string());
        let entries = tools::entries(doc, &tool.feature, arm.field);
        Some(
            entries
                .iter()
                .map(|e| (e, tools::joint::face_of(e)))
                .map(|(end, e)| match resolve(&self.scene, self.picking.lines(), e) {
                    _ if tools::curve::step_of(end).is_some() => {
                        let id = tools::curve::step_of(end).unwrap_or_default();
                        (crate::timeline::labels::name_of(doc, id), tools::feature(doc, id).is_some())
                    }
                    Some(Pick::Plane { id }) => (super::mirror::plane_label(doc, &id), self.plane_of(&id).is_some()),
                    Some(Pick::Sketch { feature: id }) => {
                        (crate::timeline::labels::name_of(doc, &id), tools::feature(doc, &id).is_some())
                    }
                    found => row_label(e, found.as_ref(), &body),
                })
                .collect(),
        )
    }

    pub fn holds_targets(&self) -> bool {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return false };
        tool.arm.is_some_and(|a| !tools::entries(doc, &tool.feature, a.field).is_empty())
    }

    /// Drops the armed field's entry `i`, as clicking it again in the view would.
    pub fn remove_target(&mut self, i: usize, cx: &mut Context<Self>) {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return };
        let Some(arm) = tool.arm else { return };
        let Some(entry) = tools::entries(doc, &tool.feature, arm.field).into_iter().nth(i) else { return };
        self.drop_held(cx);
        if let Some(Err(why)) = self.run_edit(|r, d| r.pick(d, entry.clone(), Some(entry)), cx) {
            self.say(why, cx);
        }
    }

    pub fn held_target(&self) -> Option<usize> {
        self.picking.held_target
    }

    /// A clicked row stays lit after the pointer leaves it, until another is clicked or the list changes.
    pub fn hold_target(&mut self, i: usize, cx: &mut Context<Self>) {
        self.picking.held_target = Some(i);
        self.light_target(Some(i), cx);
    }

    /// The pointer left the rows: the held one, if any, stays lit.
    pub fn leave_target(&mut self, cx: &mut Context<Self>) {
        self.light_target(self.picking.held_target, cx);
    }

    pub(super) fn drop_held(&mut self, cx: &mut Context<Self>) {
        self.picking.held_target = None;
        self.light(None, cx);
    }

    /// Lights the armed field's entry `i` in the view, None clears it.
    pub fn light_target(&mut self, i: Option<usize>, cx: &mut Context<Self>) {
        let pick = i.and_then(|i| {
            let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
            let entry = tools::entries(doc, &tool.feature, tool.arm?.field).into_iter().nth(i)?;
            resolve(&self.scene, self.picking.lines(), &entry)
        });
        self.light(pick, cx);
    }

    /// The edges of the armed pick, by scene body and edge index.
    pub(super) fn arm_edges(&self) -> Vec<(usize, usize)> {
        self.arm_picks()
            .iter()
            .filter_map(|p| match p {
                Pick::Edge { body, edge, .. } => Some((self.scene.body_index(body)?, *edge as usize)),
                _ => None,
            })
            .collect()
    }
}
