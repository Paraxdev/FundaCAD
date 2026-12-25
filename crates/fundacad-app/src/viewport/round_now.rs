//! A dragged round or chamfer shown at the size the pointer says, made in the app until the engine's own shape is
//! there. A size the engine refused keeps the last one that built on screen, whoever made it.

use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;
use serde_json::Value;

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

#[cfg(test)]
impl RoundNow {
    pub(super) fn blank(feature: &str) -> Self {
        Self {
            feature: feature.into(),
            kind: Treatment::Fillet,
            bases: None,
            build: 0,
            good: 0.0,
            refused: None,
            held: Vec::new(),
            drawn: None,
        }
    }
}

impl Viewport {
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
        let entries = tools::entries(self.doc()?, id, "edges");
        let lines: Vec<_> = entries.iter().filter_map(|e| self.picking.ghosts.line_vec(e).cloned()).collect();
        Some((id.clone(), if lines.len() == entries.len() { lines } else { Vec::new() }))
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
            self.round_now = Some(RoundNow {
                feature: id.clone(),
                kind,
                bases: None,
                build: self.faces.builds,
                good,
                refused: None,
                held: self.built.clone(),
                drawn: None,
            });
        }
        if (dragged.is_none() && !behind) || self.win.display.view_mode == ViewMode::Pathtraced {
            self.round_now = None;
            return self.round_uncover();
        }
        let Some(mut r) = self.round_now.take() else { return };
        self.round_step(&mut r, dragged.map(|d| d.1), behind);
        self.round_now = Some(r);
    }

    fn round_step(&mut self, r: &mut RoundNow, lines: Option<Vec<Vec<Vec3>>>, behind: bool) {
        let origin = self.tool.as_ref().is_some_and(|t| t.feature == r.feature && t.at_origin());
        let asked = match origin {
            true => Some((r.kind, 0.0)),
            false => self.doc().and_then(|d| size_in(d, &r.feature, r.kind)),
        };
        if let Some((kind, _)) = asked.filter(|(k, _)| *k != r.kind) {
            (r.kind, r.refused, r.good, r.drawn) = (kind, None, 0.0, None);
        }
        let failed = self.issues.iter().any(|i| i.feature_id == r.feature && !i.warning && !i.note);
        let fresh = self.faces.builds != r.build;
        r.build = self.faces.builds;
        if fresh && !failed {
            r.held.clone_from(&self.built);
        }
        if let Some((_, size)) = asked.filter(|_| !behind && fresh) {
            match failed {
                true => r.refused = Some(r.refused.map_or(size, |was| was.min(size))),
                false => r.good = size,
            }
        }
        if let Some(lines) = lines {
            // Materials on single faces go by the numbers of the newest mesh.
            let own_faces = fresh && !failed && self.face_finishes().iter().any(|f| !f.is_empty());
            if r.bases.as_ref().is_none_or(|b| b.is_empty() && fresh) || own_faces {
                let found = self.round_bases(&r.feature, (r.kind, r.good), &lines);
                if r.bases.is_none() || !found.is_empty() {
                    r.bases = Some(found);
                }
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
        let covers = covers.unwrap_or_default();
        // What is not drawn here holds the engine's last shape through a build that refused the size.
        let hold: Vec<SceneBody> = (0..self.scene.bodies.len())
            .filter(|_| failed)
            .filter_map(|i| {
                let now = &self.scene.engine_body(i).source;
                let was = r.held.iter().find(|h| h.id == now.id)?;
                let ours = covers.iter().any(|(id, _)| *id == now.id) || Arc::ptr_eq(was, now);
                (!ours).then(|| SceneBody::new(was.clone()))
            })
            .collect();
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

    /// The bodies whose dragged edges the app can round, each with all of its edges or not at all.
    fn round_bases(&self, feature: &str, was: (Treatment, f64), lines: &[Vec<Vec3>]) -> Vec<Base> {
        let entries = self.doc().map(|d| tools::entries(d, feature, "edges")).unwrap_or_default();
        // Two picks can name one edge.
        let mut once: Vec<&Vec<Vec3>> = Vec::new();
        for l in lines {
            if !once.contains(&l) {
                once.push(l);
            }
        }
        let wanted = if once.is_empty() { entries.len() } else { once.len() };
        // A body that touches the picked one can have the same line.
        let on = |b: &SceneBody| entries.iter().any(|e| e["body"].as_str().is_none_or(|id| id == b.source.id));
        let (mut found, mut edges) = (Vec::new(), 0);
        for b in (0..self.scene.bodies.len()).map(|i| self.scene.engine_body(i)) {
            let mine: Vec<Vec<Vec3>> =
                once.iter().filter(|l| on(b) && b.lines.contains(l)).map(|l| l.to_vec()).collect();
            let base = Base::new(b, feature, was, &mine);
            edges += base.as_ref().map_or(mine.len(), Base::edges);
            found.extend(base);
        }
        // Fewer than the feature has: the mesh on screen is from before the last of them was picked.
        if edges < wanted {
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
