//! The Project tool in the view, FundaCAD 1's ProjectFlow: the model edge or face under the cursor lights, a click
//! asks the engine to project it onto the sketch plane, and each rebuild's projection refresh patches the curves.

use gpui::*;
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::{self, tr};
use crate::selection::Pick;
use crate::sketch::plane_edges;
use crate::sketch::project::{self, Target};
use crate::sketch::Tool;

/// FC1's valve: refreshes that change the document this many rebuilds running stop until the model is edited.
const STREAK: u32 = 5;

#[derive(Default)]
pub(super) struct ProjectUi {
    /// The face lit under the cursor.
    lit: Option<(String, u32)>,
    /// The model edge lit under the cursor.
    edge: Option<(usize, usize)>,
    /// The other shown sketch's curve under the cursor, by sketch and shape.
    curve: Option<(String, String)>,
    /// A projection request is out, a second click would race it.
    busy: bool,
    streak: u32,
    /// The viewport's edit count the streak counts from, a person's edit or undo rearms the valve as in FC1.
    since: u64,
    pub(super) filter: project::Filter,
    shown: std::cell::RefCell<project::Shown>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Valve {
    Apply,
    Skip,
    /// Skip, and say once that the refresh paused.
    Paused,
}

impl ProjectUi {
    /// FC1's projection valve: `STREAK` document changing refreshes in a row pause it, a rebuild with nothing to
    /// refresh or a person's edit, undo or open (`changes` moving on) rearms it.
    pub(super) fn valve(&mut self, changes: u64, any: bool) -> Valve {
        if self.since != changes {
            self.since = changes;
            self.streak = 0;
        }
        if !any {
            self.streak = 0;
            return Valve::Skip;
        }
        if self.streak < STREAK {
            return Valve::Apply;
        }
        if self.streak == STREAK {
            self.streak += 1;
            return Valve::Paused;
        }
        Valve::Skip
    }
}

impl Viewport {
    pub(super) fn projecting(&self) -> bool {
        self.sketch.as_ref().is_some_and(|e| e.tool == Tool::Project)
    }

    fn project_target(
        &self,
        position: Point<Pixels>,
    ) -> Option<(Target, Option<(usize, usize)>, Option<(String, u32)>)> {
        if self.sketch_project.filter == project::Filter::SketchCurves {
            let (session, e) = (self.session.as_ref()?, self.sketch.as_ref()?);
            let (o, d) = self.ray_at(position);
            let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
            let mut shown = self.sketch_project.shown.borrow_mut();
            let (sketch, entity) = project::curve_at(shown.editors(&session.doc, &e.feature), o, d, tol)?;
            return Some((Target::SketchCurve { sketch, entity }, None, None));
        }
        let silhouette = self.sketch_project.filter == project::Filter::Silhouette;
        let (face, edge) = self.picks_at(position, super::select::EdgeReach::Tool);
        if let Some((bi, ei, Pick::Edge { body, mid, .. })) = edge {
            let t = if silhouette { Target::Silhouette { body } } else { Target::Edge { body, point: mid } };
            return Some((t, Some((bi, ei)), None));
        }
        match face? {
            Pick::Face { body, face, point, .. } => {
                let t = if silhouette {
                    Target::Silhouette { body: body.clone() }
                } else {
                    Target::Face { body: body.clone(), point }
                };
                Some((t, None, Some((body, face))))
            }
            _ => None,
        }
    }

    /// Lights what a Project click would take.
    pub(super) fn project_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.projecting() {
            return self.project_unlight(cx);
        }
        let target = self.project_target(position);
        let curve = match &target {
            Some((Target::SketchCurve { sketch, entity }, _, _)) => Some((sketch.clone(), entity.clone())),
            _ => None,
        };
        if curve != self.sketch_project.curve {
            self.sketch_project.curve = curve;
            cx.notify();
        }
        let (edge, face) = target.map_or((None, None), |(_, e, f)| (e, f));
        if edge != self.sketch_project.edge {
            self.sketch_project.edge = edge;
            self.picking.hover_edge = edge;
            cx.notify();
        }
        if face != self.sketch_project.lit {
            if let Some(old) = std::mem::replace(&mut self.sketch_project.lit, face.clone()) {
                self.clear_highlight(&old, cx);
            }
            if face.is_some() {
                self.set_highlight(face, cx);
            }
        }
    }

    /// Drops the light Project put up once the tool or the sketch is gone, leaving any other tool's light alone.
    pub(super) fn project_unlight(&mut self, cx: &mut Context<Self>) {
        if self.projecting() {
            return;
        }
        if let Some(old) = self.sketch_project.lit.take() {
            self.clear_highlight(&old, cx);
        }
        if self.sketch_project.curve.take().is_some() {
            cx.notify();
        }
        if let Some(edge) = self.sketch_project.edge.take() {
            if self.picking.hover_edge == Some(edge) {
                self.picking.hover_edge = None;
                cx.notify();
            }
        }
    }

    /// Forgets what Project lit, so coming back over the same edge lights it again.
    pub(super) fn project_forget(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.sketch_project.lit.take() {
            self.clear_highlight(&old, cx);
        }
        self.sketch_project.curve = None;
        self.sketch_project.edge = None;
    }

    /// projectFlow.ts projectHover's preview: the hovered curve of another shown sketch, on its own plane.
    pub(super) fn project_hover_lines(&self) -> Option<(crate::sketch::Plane, Vec<Vec<glam::DVec2>>)> {
        let (sketch, entity) = self.sketch_project.curve.as_ref().filter(|_| self.projecting())?;
        let (session, open) = (self.session.as_ref()?, self.sketch.as_ref()?);
        let mut shown = self.sketch_project.shown.borrow_mut();
        let e = shown.editors(&session.doc, &open.feature).iter().find(|e| e.feature == *sketch)?;
        Some((e.plane, e.shape_lines(entity)))
    }

    /// A press with Project armed, true when it took it.
    pub(super) fn project_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if !self.projecting() {
            return false;
        }
        if self.sketch_project.busy {
            return true;
        }
        match self.project_target(position) {
            Some((target, _, _)) => match self.sketch.as_ref().and_then(|e| e.projected_already(&target)) {
                Some(key) => self.say(i18n::t(key), cx),
                None => self.project_request(target, cx),
            },
            None if self.sketch_project.filter == project::Filter::SketchCurves => {
                let own = self
                    .sketch_point(position)
                    .zip(self.sketch.as_ref())
                    .is_some_and(|(p, e)| e.nearest(p, crate::sketch::snap::PIXEL_TOL / self.px_per_mm()).is_some());
                if own {
                    self.say(i18n::t("sketch.project.ownCurves"), cx);
                }
            }
            None => {}
        }
        true
    }

    /// projectPanel.ts's filter chips, ProjectFilterBar.vue as a value popup centred at the top of the view.
    pub(super) fn project_chips(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.projecting() {
            return None;
        }
        let at = chips_at(self.win.bounds, crate::shell::value_popup::room::size().0);
        let mut popup = crate::shell::value_popup::ValuePopup::new("project-filter").at(Some(at));
        for (filter, key) in project::Filter::CHIPS {
            let me = cx.entity().downgrade();
            popup = popup.chip(i18n::t(key), self.sketch_project.filter == filter, move |_, cx| {
                let _ = me.update(cx, |v, cx| {
                    v.sketch_project.filter = filter;
                    cx.notify();
                });
            });
        }
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(popup.render(
            &t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| {
                    v.escape_local(cx);
                });
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| {
                    v.escape_local(cx);
                });
            },
        ))
    }

    /// The `projectGeometry` fields that project `sources` onto the open sketch's plane.
    fn project_fields(&self, sources: Vec<Value>) -> Option<Map<String, Value>> {
        let (session, e) = (self.session.as_ref()?, self.sketch.as_ref()?);
        let doc = project::prefix_doc(&session.doc, &e.feature);
        let plane = crate::sketch::feature(&session.doc, &e.feature)
            .and_then(|f| f.get("plane").cloned())
            .unwrap_or_else(|| e.plane.spec());
        let mut fields = Map::new();
        fields.insert("document".into(), Value::Object(doc));
        fields.insert("plane".into(), plane);
        fields.insert("sources".into(), Value::Array(sources));
        Some(fields)
    }

    /// Reads the model edges lying in the open sketch's plane again when the sketch or the scene changed.
    pub(super) fn sync_plane_edges(&mut self) {
        let Some(e) = self.sketch.as_ref() else { return };
        let ptrs: Vec<usize> = self.scene.bodies.iter().map(|b| std::sync::Arc::as_ptr(&b.lines) as usize).collect();
        let (o, n) = (e.plane.origin, e.plane.n);
        let key = (ptrs, [o.x, o.y, o.z, n.x, n.y, n.z], self.win.scene_revision);
        if e.edges_key.as_ref() == Some(&key) {
            return;
        }
        let meshes = self.session.as_ref().map(|s| plane_edges::mesh_imports(&s.doc)).unwrap_or_default();
        let bodies = self.scene.bodies.iter().map(|b| plane_edges::BodyEdges {
            id: &b.source.id,
            lines: &b.lines,
            mesh: b.source.face_owners.iter().flatten().any(|o| meshes.skip_facets(o, b.lines.len())),
        });
        let found = plane_edges::plane_edges(bodies, &e.plane, (self.radius * 2.0) as f64);
        if let Some(e) = self.sketch.as_mut() {
            e.face_anchors = plane_edges::face_anchors(&found);
            e.plane_edges = found;
            e.edge_hot.clear();
            e.edges_key = Some(key);
        }
    }

    /// FundaCAD 1's offsetModelEdges: the plane edges an Offset click took are projected, then the offset starts on
    /// the clicked one as on a sketch curve.
    pub(super) fn offset_edges_request(&mut self, chain: Vec<usize>, cx: &mut Context<Self>) {
        let Some(e) = self.sketch.as_ref() else { return };
        let sources: Vec<Value> = chain.iter().filter_map(|&k| e.plane_edges.get(k)).map(|x| x.source()).collect();
        if sources.is_empty() {
            return;
        }
        let Some(fields) = self.project_fields(sources.clone()) else { return };
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else { return };
        let sketch = e.feature.clone();
        let Some(req) = self.sketch.as_mut().map(|e| e.begin_edge_request()) else { return };
        let opened = self.win.opened;
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request("projectGeometry", fields) }).await;
            Self::while_open(&this, opened, cx, |v, cx| {
                let Some(e) = v.sketch.as_mut().filter(|e| e.feature == sketch) else { return };
                match projected_curves(answer.map_err(|r| r.message), sources.len()) {
                    Ok(curves) => {
                        e.offset_from_edges(req, &sources.into_iter().zip(curves).collect::<Vec<_>>());
                    }
                    Err(m) if e.edge_wait == Some(req) => {
                        e.edge_request_failed(req);
                        v.say(m, cx);
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the engine to project `target` onto the open sketch's plane.
    pub(super) fn project_request(&mut self, target: Target, cx: &mut Context<Self>) {
        let source = target.source();
        let (Some(session), Some(e)) = (self.session.as_ref(), self.sketch.as_ref()) else { return };
        let Some(fields) = self.project_fields(vec![source.clone()]) else { return };
        let client = session.client.clone();
        let sketch = e.feature.clone();
        self.sketch_project.busy = true;
        let opened = self.win.opened;
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request("projectGeometry", fields) }).await;
            Self::while_open(&this, opened, cx, |v, cx| {
                v.sketch_project.busy = false;
                // A reply that lands after the sketch closed or the tool changed is dropped, as FC1 does.
                if !v.sketch.as_ref().is_some_and(|e| e.feature == sketch && e.tool == Tool::Project) {
                    return;
                }
                let r = projected_curves(answer.map_err(|r| r.message), 1).map(|mut c| c.remove(0));
                match r {
                    Ok(curves) => v.sketch_do(cx, |e| e.add_projected(&source, &curves)),
                    Err(m) => v.say(m, cx),
                }
            });
        })
        .detach();
    }

    /// Patches projected curves from a rebuild's `projectionUpdates`, out of undo as FC1's derived commit is.
    pub(super) fn apply_projection_updates(&mut self, result: &Map<String, Value>, cx: &mut Context<Self>) {
        let updates = result.get("projectionUpdates").and_then(Value::as_array).cloned().unwrap_or_default();
        match self.sketch_project.valve(self.win.changes, !updates.is_empty()) {
            Valve::Apply => {}
            Valve::Skip => return,
            Valve::Paused => return self.say(i18n::t("sketch.project.paused"), cx),
        }
        let Some(session) = self.session.as_mut() else { return };
        let mut lost = false;
        for sid in project::went_stale(&updates) {
            let name = crate::sketch::feature(&session.doc, &sid)
                .and_then(|f| f.get("name").and_then(Value::as_str))
                .unwrap_or(&sid)
                .to_string();
            self.said = Some(tr!("sketch.project.lostSource", sketch = name));
            lost = true;
        }
        let edited = session.edit(move |d| {
            let Some(fs) = d.get_mut("features").and_then(Value::as_array_mut) else { return Ok(()) };
            for f in fs.iter_mut() {
                let Some(id) = f.get("id").and_then(Value::as_str).map(str::to_string) else { continue };
                if let Some(es) = f.get_mut("entities").and_then(Value::as_array_mut) {
                    project::apply_updates(es, &id, &updates);
                }
            }
            Ok(())
        });
        if let Ok(Some(_)) = edited {
            self.sketch_project.streak += 1;
            self.sketch_sync(cx);
        }
        if lost {
            self.fade_said(cx);
        }
    }
}

/// ProjectFilterBar.vue's place: 10 px under the view's top, centred on it by the bar's laid out width `w`.
pub(super) fn chips_at(view: Bounds<Pixels>, w: f32) -> Point<Pixels> {
    point(view.center().x - px(w / 2.), view.origin.y + px(10.))
}

/// Each source's curves from a `projectGeometry` answer for `n` sources, or the message of the first that failed.
pub(super) fn projected_curves(
    answer: Result<Map<String, Value>, String>,
    n: usize,
) -> Result<Vec<Vec<Value>>, String> {
    let m = answer?;
    let Some(results) = m.get("results").and_then(Value::as_array).filter(|r| r.len() >= n) else {
        return Err(m.get("error").map_or_else(|| i18n::t("sketch.project.failed"), error_text));
    };
    results[..n]
        .iter()
        .map(|r| match r.get("ok").and_then(Value::as_bool) {
            Some(true) => Ok(r["curves"].as_array().cloned().unwrap_or_default()),
            _ => Err(r.get("error").map_or_else(|| i18n::t("sketch.project.failed"), error_text)),
        })
        .collect()
}

fn error_text(e: &Value) -> String {
    e.get("message").and_then(Value::as_str).or(e.as_str()).map_or_else(|| e.to_string(), super::refusal::plain)
}

#[cfg(test)]
#[path = "sketch_project_tests.rs"]
mod tests;
