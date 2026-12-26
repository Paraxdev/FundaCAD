//! A dragged round or chamfer shown at the size the pointer says, made in the app until the engine's own shape is
//! there. A size the engine refused keeps the last one that built on screen, whoever made it.

use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;
use serde_json::Value;

use super::blend_tool::exact_line;
use super::display::ViewMode;
use super::round_mesh::Base;
use super::scene::SceneBody;
use super::Viewport;
use crate::edgedrag::Treatment;
use crate::plastic::Motion;
use crate::tools::{self, Doc};

pub(super) struct RoundNow {
    feature: String,
    kind: Treatment,
    /// The bodies as they are with the dragged edges sharp, None until they were asked for.
    bases: Option<Vec<Base>>,
    /// Bodies that had such edges until others were picked, shown sharp.
    rest: Vec<Base>,
    /// The picks the bases are for, as entries of the feature and as lines.
    entries: Vec<Value>,
    lines: Vec<Vec<Vec3>>,
    /// The last build looked at.
    build: u64,
    /// The last size the engine built.
    good: f64,
    /// The smallest size it refused.
    refused: Option<f64>,
    /// The engine's bodies at `good`.
    held: Vec<Arc<Body>>,
    /// The last size drawn here.
    drawn: Option<f64>,
    /// The document without the dragged feature.
    others: Doc,
    /// The first revision that has `others` as they are now.
    since: u64,
    /// The same, not counting what the parameter the drag writes changed, so a refused size keeps `held`.
    held_since: u64,
    /// The revisions `bases` and `held` were read from, older than `since` while the engine is behind on `others`.
    bases_at: u64,
    held_at: u64,
    /// The treatment and size each edit sent, by revision. The engine's rounds can be of any of these.
    sent: Vec<(u64, (Treatment, f64))>,
}

/// The treatment and size of feature `id`, a size of 0 once it is gone. None for one with a section the app does not
/// draw.
fn size_in(doc: &Doc, id: &str, kind: Treatment) -> Option<(Treatment, f64)> {
    let Some(f) = tools::feature(doc, id) else { return Some((kind, 0.0)) };
    let kind = f.get("type").and_then(Value::as_str).and_then(Treatment::of)?;
    let is = |field: &str, plain: &[&str]| match f.get(field) {
        None | Some(Value::Null) => true,
        Some(v) => v.as_str().is_some_and(|v| plain.contains(&v)),
    };
    let round = f.get("profile").is_none_or(|p| p.is_null() || p.as_f64() == Some(0.0));
    let plain = round
        && f.get("distance2").is_none_or(Value::is_null)
        && f.get("suppressed").and_then(Value::as_bool) != Some(true)
        && is("chamferType", &["equal"])
        && is("sizeType", &["radius"])
        && is("continuity", &["G1"]);
    plain.then(|| f.get(kind.field())?.as_f64().map(|v| (kind, v.max(0.0))))?
}

/// The features of `doc` but `id`, and the rest of the document.
fn split<'a>(
    doc: &'a Doc,
    id: &'a str,
) -> (impl Iterator<Item = &'a Value>, impl Iterator<Item = (&'a String, &'a Value)>) {
    let features = tools::features(doc).iter().filter(move |f| f.get("id").and_then(Value::as_str) != Some(id));
    (features, doc.iter().filter(|(k, _)| *k != "features"))
}

fn others(doc: &Doc, id: &str) -> Doc {
    let (features, rest) = split(doc, id);
    let mut all: Doc = rest.map(|(k, v)| (k.clone(), v.clone())).collect();
    all.insert("features".into(), features.cloned().collect());
    all
}

/// `was` with parameter `name` as `now` has it.
fn with_param_of(was: &Doc, name: &str, now: &Doc) -> Option<Doc> {
    let mut doc = was.clone();
    fundacad_client::set_param(&mut doc, name, now.get("parameters")?.get(name)?.as_f64()?).ok()?;
    for table in ["parameters", "paramDefs"] {
        if let Some(v) = now.get(table).and_then(|t| t.get(name)) {
            doc.get_mut(table)?.as_object_mut()?.insert(name.into(), v.clone());
        }
    }
    Some(doc)
}

/// Whether `bases` round each of `lines` and no other edge.
fn fits(bases: &[Base], lines: &[Vec<Vec3>]) -> bool {
    bases.iter().all(|b| b.only_on(lines)) && lines.iter().all(|l| bases.iter().any(|b| b.has(l)))
}

#[cfg(test)]
impl RoundNow {
    pub(super) fn refuse(&mut self, size: f64) {
        self.refused = Some(size);
    }

    pub(super) fn blank(feature: &str) -> Self {
        Self {
            feature: feature.into(),
            kind: Treatment::Fillet,
            bases: None,
            rest: Vec::new(),
            entries: Vec::new(),
            lines: Vec::new(),
            build: 0,
            good: 0.0,
            refused: None,
            held: Vec::new(),
            drawn: None,
            others: Doc::new(),
            since: 0,
            held_since: 0,
            bases_at: 0,
            held_at: 0,
            sent: Vec::new(),
        }
    }
}

impl RoundNow {
    fn same_others(&self, others: &Doc, doc: &Doc) -> bool {
        let ((was, was_rest), (now, now_rest)) = (split(others, &self.feature), split(doc, &self.feature));
        was.eq(now) && was_rest.eq(now_rest)
    }

    /// Takes note of the document of revision `sent`. `param` is the parameter the drag writes.
    fn follow(&mut self, doc: &Doc, sent: u64, asked: Option<(Treatment, f64)>, param: Option<&str>) {
        if !self.same_others(&self.others, doc) {
            let own = param.and_then(|p| with_param_of(&self.others, p, doc));
            if own.is_none_or(|o| !self.same_others(&o, doc)) {
                self.held_since = sent;
            }
            self.others = others(doc, &self.feature);
            self.since = sent;
        }
        if let Some(size) = asked.filter(|a| self.sent.last().is_none_or(|(_, last)| last != a)) {
            self.sent.push((sent, size));
        }
    }

    /// The treatment and size the engine's bodies of revision `at` have.
    fn built_at(&mut self, at: u64) -> (Treatment, f64) {
        let gone = self.sent.iter().take_while(|(r, _)| *r <= at).count().saturating_sub(1);
        self.sent.drain(..gone);
        self.sent.first().filter(|(r, _)| *r <= at).map_or((self.kind, self.good), |s| s.1)
    }
}

impl Viewport {
    /// The revision of the bodies the engine has on screen.
    fn mesh_at(&self) -> u64 {
        self.datums.mesh.as_ref().map_or(0, |m| m.revision)
    }

    /// The last revision from before the drag, whose first edit is sent by now.
    fn sent_before(&self) -> u64 {
        let first = match (&self.blend, &self.push) {
            (Some(b), _) => b.first_sent(),
            (_, Some(p)) => p.sent.first().map(|(r, _)| *r),
            _ => None,
        };
        first.map_or_else(|| self.session.as_ref().map_or(0, |s| s.sent), |r| r.saturating_sub(1))
    }

    /// The fillet or chamfer a drag sizes right now, with the lines of its sharp edges where they are known.
    fn round_dragged(&self) -> Option<(String, Vec<Vec<Vec3>>)> {
        if let Some(b) = &self.blend {
            return b.drawn_here().map(|(id, lines)| (id.to_string(), lines));
        }
        if let Some(p) = &self.push {
            let ours = p.grip.motion == Motion::Radial && p.grip.press_pull.is_none();
            let kind = tools::feature(&p.before, &p.grip.feature)?.get("type")?.as_str()?;
            return (ours && Treatment::of(kind).is_some()).then(|| (p.grip.feature.clone(), Vec::new()));
        }
        let id = &self.tool.as_ref().filter(|_| self.blend_handle_held())?.feature;
        Some((id.clone(), self.tool_lines(id)))
    }

    /// The parameter that the drag of feature `id` writes its size to.
    fn round_param(&self, id: &str, kind: Treatment) -> Option<String> {
        if let Some(b) = &self.blend {
            return b.param().map(str::to_string);
        }
        if let Some(p) = &self.push {
            return p.grip.driver.param().map(str::to_string);
        }
        super::blend::bound_param(self.doc()?, id, kind.field()).ok()?
    }

    /// The sharp edges the running tool picked for feature `id`, empty unless each of them is known.
    fn tool_lines(&self, id: &str) -> Vec<Vec<Vec3>> {
        let Some(doc) = self.doc().filter(|_| self.tool.as_ref().is_some_and(|t| t.feature == id)) else {
            return Vec::new();
        };
        let line = |e: &Value| {
            let kept = self.picking.ghosts.line_vec(e).cloned();
            kept.or_else(|| exact_line(&self.scene, self.picking.lines(), e))
        };
        tools::entries(doc, id, "edges").iter().map(line).collect::<Option<_>>().unwrap_or_default()
    }

    /// Brings the round on screen in line with the document. Runs after each edit of a drag and after each build.
    pub(super) fn round_sync(&mut self) {
        let dragged = self.round_dragged();
        if dragged.is_none() && self.round_now.is_none() {
            return;
        }
        let behind = self.engine_behind();
        if let Some((id, _)) = dragged.as_ref().filter(|d| self.round_now.as_ref().is_none_or(|r| r.feature != d.0)) {
            self.round_uncover();
            let before = self.blend.as_ref().map(|b| b.before()).or(self.push.as_ref().map(|p| &p.before));
            let was = before.or(self.doc()).and_then(|d| size_in(d, id, Treatment::Fillet));
            let (kind, good) = was.unwrap_or((Treatment::Fillet, 0.0));
            let at = self.mesh_at();
            self.round_now = Some(RoundNow {
                feature: id.clone(),
                kind,
                bases: None,
                rest: Vec::new(),
                entries: Vec::new(),
                lines: Vec::new(),
                build: self.faces.builds,
                good,
                refused: None,
                held: self.built.clone(),
                drawn: None,
                others: self.doc().map(|d| others(d, id)).unwrap_or_default(),
                since: self.sent_before(),
                held_since: self.sent_before(),
                bases_at: at,
                held_at: at,
                sent: vec![(0, (kind, good))],
            });
        }
        if (dragged.is_none() && !behind) || self.win.display.view_mode == ViewMode::Pathtraced {
            self.round_now = None;
            return self.round_uncover();
        }
        let Some(mut r) = self.round_now.take() else { return };
        let dragging = dragged.is_some();
        let lines = dragged.map_or_else(|| self.tool_lines(&r.feature), |d| d.1);
        self.round_step(&mut r, lines, dragging, behind);
        self.round_now = Some(r);
    }

    fn round_step(&mut self, r: &mut RoundNow, lines: Vec<Vec<Vec3>>, dragging: bool, behind: bool) {
        let origin = self.tool.as_ref().is_some_and(|t| t.feature == r.feature && t.at_origin());
        let asked = match origin {
            true => Some((r.kind, 0.0)),
            false => self.doc().and_then(|d| size_in(d, &r.feature, r.kind)),
        };
        if let Some((kind, _)) = asked.filter(|(k, _)| *k != r.kind) {
            (r.kind, r.refused, r.good, r.drawn) = (kind, None, 0.0, None);
        }
        if let Some((doc, session)) = self.doc().zip(self.session.as_ref()) {
            r.follow(doc, session.sent, asked, self.round_param(&r.feature, r.kind).as_deref());
        }
        let at = self.mesh_at();
        let failed = self.issues.iter().any(|i| i.feature_id == r.feature && !i.warning && !i.note);
        let fresh = self.faces.builds != r.build;
        r.build = self.faces.builds;
        if fresh && !failed {
            r.held.clone_from(&self.built);
            r.held_at = at;
        }
        if let Some((_, size)) = asked.filter(|_| !behind && fresh) {
            match failed {
                true => r.refused = Some(r.refused.map_or(size, |was| was.min(size))),
                false => {
                    r.good = size;
                    r.refused = r.refused.filter(|no| size < *no);
                }
            }
        }
        self.round_picks(r, &lines);
        if dragging && self.doc().is_some_and(|d| tools::feature(d, &r.feature).is_some()) {
            // Materials on single faces go by the numbers of the newest mesh.
            let own_faces = fresh && !failed && self.face_finishes().iter().any(|f| !f.is_empty());
            let stale = fresh && r.bases_at < r.since;
            if r.bases.as_ref().is_none_or(|b| b.is_empty() && fresh) || own_faces || stale {
                self.round_remake(r, &lines, at, failed);
            }
        }
        if !behind && !failed {
            r.drawn = asked.map(|a| a.1);
            return self.round_uncover();
        }
        let refused = |size: f64| r.refused.is_some_and(|no| size >= no);
        let size = asked.map(|(_, size)| if refused(size) { r.good } else { size });
        let bases = r.bases.as_deref().unwrap_or_default();
        let made = |size: f64| bases.iter().map(|b| Some((b.body_id().to_string(), b.at(r.kind, size)?))).collect();
        let mut covers: Option<Vec<(String, SceneBody)>> = None;
        if !bases.is_empty() && size.is_some() {
            for size in [size, r.drawn].into_iter().flatten() {
                covers = made(size);
                if covers.is_some() {
                    r.drawn = Some(size);
                    break;
                }
            }
        }
        let mut covers = covers.unwrap_or_default();
        covers.extend(r.rest.iter().filter_map(|b| Some((b.body_id().to_string(), b.at(r.kind, 0.0)?))));
        // What is not drawn here holds the engine's last shape through a build that refused the size.
        let hold: Vec<Arc<Body>> = (0..self.scene.bodies.len())
            .filter(|_| failed && r.held_at >= r.held_since)
            .filter_map(|i| {
                let now = &self.scene.engine_body(i).source;
                let was = r.held.iter().find(|h| h.id == now.id)?;
                let ours = covers.iter().any(|(id, _)| *id == now.id) || Arc::ptr_eq(was, now);
                (!ours).then(|| was.clone())
            })
            .collect();
        let hold = hold.into_iter().map(|b| self.scene.take_cover(&b).unwrap_or_else(|| SceneBody::new(b)));
        let hold: Vec<SceneBody> = hold.collect();
        let all: Vec<SceneBody> = covers.into_iter().map(|c| c.1).chain(hold).collect();
        let mut any = self.scene.uncover();
        for body in all {
            if let Some(i) = self.scene.body_index(&body.source.id) {
                self.scene.cover(i, body);
                any = true;
            }
        }
        if any {
            self.round_shown();
        }
    }

    /// Reads the bases off the engine's bodies of revision `at`.
    fn round_remake(&self, r: &mut RoundNow, lines: &[Vec<Vec3>], at: u64, failed: bool) {
        // A refused round is not on the bodies at all, so its edges are told by the bases before.
        let edges: Vec<Vec<Vec3>> = match &r.bases {
            Some(old) if failed && lines.is_empty() => old.iter().flat_map(Base::sharp_lines).collect(),
            _ => lines.to_vec(),
        };
        let built = r.built_at(at);
        let found = self.round_bases(r, built, &edges, &[]);
        let caught_up = at >= r.since && !failed;
        if r.bases.is_none() || !found.is_empty() || (r.bases_at < r.since && caught_up) {
            if r.bases_at < r.since {
                let engine = |b: &Base| {
                    let i = self.scene.body_index(b.body_id())?;
                    Base::new(self.scene.engine_body(i), &r.feature, built, &[])
                };
                r.rest = r.rest.iter().filter_map(engine).collect();
            }
            r.bases = Some(found);
            r.bases_at = at;
        }
    }

    /// Makes the bases anew once the feature has other edges than they were made for, which can be before the engine
    /// has built those.
    fn round_picks(&self, r: &mut RoundNow, lines: &[Vec<Vec3>]) {
        let entries = self.doc().map(|d| tools::entries(d, &r.feature, "edges")).unwrap_or_default();
        // A drag at size 0 has no feature yet.
        if entries.is_empty() {
            return;
        }
        let other = match lines.is_empty() {
            true => !r.entries.is_empty() && entries != r.entries,
            false => lines != r.lines,
        };
        r.entries = entries;
        if !lines.is_empty() {
            r.lines = lines.to_vec();
        }
        let Some(old) = r.bases.take_if(|b| other && (lines.is_empty() || !fits(b, lines))) else { return };
        (r.refused, r.drawn) = (None, None);
        let old: Vec<Base> = old.into_iter().chain(std::mem::take(&mut r.rest)).collect();
        // Without lines nothing tells whether the round on screen is on the new edges.
        let found = if lines.is_empty() { Vec::new() } else { self.round_bases(r, (r.kind, r.good), lines, &old) };
        if !found.is_empty() {
            r.rest = old.into_iter().filter(|o| found.iter().all(|f| f.body_id() != o.body_id())).collect();
        }
        r.bases = Some(found);
    }

    /// The bodies whose dragged edges the app can round, each with all of its edges or not at all. A body in `old` is
    /// taken from there, as the engine's can still have the round on other edges.
    fn round_bases(&self, r: &RoundNow, built: (Treatment, f64), lines: &[Vec<Vec3>], old: &[Base]) -> Vec<Base> {
        let entries = self.doc().map(|d| tools::entries(d, &r.feature, "edges")).unwrap_or_default();
        // A body that touches the picked one can have the same line.
        let on = |b: &SceneBody| entries.iter().any(|e| e["body"].as_str().is_none_or(|id| id == b.source.id));
        let picked = |b: &SceneBody| if on(b) { b.lines_along(lines) } else { Vec::new() };
        let resharpened = |base: &Base| {
            let sharp = base.at(r.kind, 0.0)?;
            Base::new(&sharp, &r.feature, (Treatment::Fillet, 0.0), &picked(&sharp))
        };
        let (mut found, mut edges) = (Vec::new(), 0);
        for b in (0..self.scene.bodies.len()).map(|i| self.scene.engine_body(i)) {
            let base = match old.iter().find(|o| o.body_id() == b.source.id) {
                Some(o) => resharpened(o),
                None => {
                    let mine = picked(b);
                    let base = Base::new(b, &r.feature, built, &mine);
                    edges += base.as_ref().map_or(mine.len(), Base::edges);
                    let whole = |b: &Base| lines.is_empty() || b.only_on(lines) && mine.iter().all(|l| b.has(l));
                    base.and_then(|b| if whole(&b) { Some(b) } else { resharpened(&b) })
                }
            };
            found.extend(base);
        }
        // Fewer than the feature has: the mesh on screen is from before the last of them was picked.
        let all = if lines.is_empty() { edges >= entries.len() } else { fits(&found, lines) };
        if !all {
            found.clear();
        }
        found
    }

    /// Whether the round itself stands on screen, so no band marks it.
    pub(super) fn round_drawn(&self) -> bool {
        self.round_now.is_some() && self.scene.covered()
    }

    fn round_uncover(&mut self) {
        if self.scene.uncover() {
            self.round_shown();
        }
    }

    fn round_shown(&mut self) {
        self.win.scene_revision += 1;
        self.picking.rescan(&self.scene);
        self.blend_ghosts_rescan();
    }
}
