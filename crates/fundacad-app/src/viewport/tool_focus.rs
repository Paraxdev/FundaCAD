//! Where on screen the running tool works: what it was given and its handle, for the settings card to keep clear of.

#[cfg(test)]
#[path = "tool_focus_tests.rs"]
mod tests;

use std::cell::RefCell;

use glam::Vec3;
use gpui::{point, px, Bounds, Pixels, Point};
use serde_json::Value;

use super::edges::span_of;
use super::resolve::resolve;
use super::scene::SceneBody;
use super::Viewport;
use crate::selection::{Pick, PickKind};
use crate::tools;

type Span = (Vec3, Vec3);

/// Half the side of the square a handle and its arrow take around the point they stand on.
const HANDLE: f32 = 44.;
/// Past this many picks the rest adds nothing to where a card goes.
const MOST: usize = 24;

/// The spans of the picks, kept because reading a face walks all triangles of its body.
#[derive(Default)]
pub(super) struct Cache(RefCell<Option<(u64, Vec<Value>, Vec<Span>)>>);

fn face_span(body: &SceneBody, face: u32) -> Option<Span> {
    super::scene::span(body.vertices.iter().filter(|v| v.face == face).map(|v| v.position()))
}

fn corners((lo, hi): Span) -> impl Iterator<Item = Vec3> {
    let pick = |on: bool, a: f32, b: f32| if on { b } else { a };
    (0..8)
        .map(move |i| Vec3::new(pick(i & 1 > 0, lo.x, hi.x), pick(i & 2 > 0, lo.y, hi.y), pick(i & 4 > 0, lo.z, hi.z)))
}

/// The box around `points`, cut to `view`. None when nothing of it is in view.
pub(super) fn around(points: impl Iterator<Item = Point<Pixels>>, view: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let (lo, hi) = points.fold(None, |span: Option<(Point<Pixels>, Point<Pixels>)>, p| {
        Some(span.map_or((p, p), |(lo, hi)| (point(lo.x.min(p.x), lo.y.min(p.y)), point(hi.x.max(p.x), hi.y.max(p.y)))))
    })?;
    let lo = point(lo.x.max(view.left()), lo.y.max(view.top()));
    let hi = point(hi.x.min(view.right()), hi.y.min(view.bottom()));
    (lo.x <= hi.x && lo.y <= hi.y).then(|| Bounds::from_corners(lo, hi))
}

fn handle_box(at: Point<Pixels>, r: f32, view: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let r = px(r);
    around([point(at.x - r, at.y - r), point(at.x + r, at.y + r)].into_iter(), view)
}

impl Viewport {
    /// The boxes on screen, in window space, of the running tool's faces, edges and areas and of its handle.
    pub fn tool_focus(&self) -> Vec<Bounds<Pixels>> {
        if let Some(at) = self.freeform_focus() {
            return self.projector()(at)
                .and_then(|at| handle_box(at, 2. * HANDLE, self.win.bounds))
                .into_iter()
                .collect();
        }
        let (Some(run), Some(doc)) = (self.running(), self.doc()) else { return Vec::new() };
        let view = self.win.bounds;
        let project = self.projector();
        let mut fields: Vec<&str> = vec!["face", "faces", "edges"];
        for t in run.need.iter().filter(|t| matches!(t.kind, PickKind::Face | PickKind::Edge | PickKind::Body)) {
            if !fields.contains(&t.field) {
                fields.push(t.field);
            }
        }
        let entries: Vec<Value> =
            fields.into_iter().flat_map(|f| tools::entries(doc, &run.feature, f)).take(MOST).collect();
        let mut out: Vec<Bounds<Pixels>> =
            self.spans(entries).into_iter().filter_map(|s| around(corners(s).filter_map(&project), view)).collect();
        for a in self.held_areas().into_iter().take(MOST) {
            let ring = a.outline.iter().map(|p| a.plane.to_3d(*p).as_vec3());
            out.extend(around(ring.filter_map(&project), view));
        }
        if let Some((at, _)) = self.popup_root() {
            out.extend(handle_box(at, HANDLE, view));
        }
        out
    }

    /// The box on screen around the bodies in view, in window space.
    pub fn tool_model(&self) -> Option<Bounds<Pixels>> {
        around(corners(self.scene.aabb()?).filter_map(self.projector()), self.win.bounds)
    }

    fn spans(&self, entries: Vec<Value>) -> Vec<Span> {
        let mut kept = self.focus.0.borrow_mut();
        if let Some((_, _, spans)) = kept.as_ref().filter(|(r, e, _)| *r == self.scene.revision && *e == entries) {
            return spans.clone();
        }
        let lines = self.picking.lines();
        let body = |id: &str| self.scene.body_index(id);
        let spans: Vec<Span> = entries
            .iter()
            .filter_map(|e| match resolve(&self.scene, lines, tools::joint::face_of(e))? {
                Pick::Face { body: id, face, .. } => face_span(&self.scene.bodies[body(&id)?], face),
                Pick::Edge { body: id, edge, .. } => {
                    span_of(lines.get(body(&id)?)?.get(edge as usize..=edge as usize)?)
                }
                Pick::Body { body: id } => self.scene.bodies[body(&id)?].extent(),
                _ => None,
            })
            .collect();
        *kept = Some((self.scene.revision, entries, spans.clone()));
        spans
    }
}
