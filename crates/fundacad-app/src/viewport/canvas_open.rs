//! FundaCAD 1's viewport double click (viewportWiring.ts onDoubleClick): a shown sketch's profile opens that sketch,
//! else what a single click there takes opens the step that made it, a face its feature, a datum its datum feature.
//! The shell opens it as a History row double click does.

#[cfg(test)]
#[path = "canvas_open_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::*;
use serde_json::Value;

use super::datums::geom::{self, Mark};
use super::Viewport;
use crate::selection::{Mods, Pick};
use crate::tools::Doc;

/// How near on screen a datum point or axis takes the pointer, FC1's marker size.
const POINT_REACH: f32 = 8.0;
const AXIS_REACH: f32 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasOpen {
    pub id: String,
}

impl EventEmitter<CanvasOpen> for Viewport {}

/// What lies under the pointer, each by the step it belongs to.
#[derive(Default)]
pub(super) struct Under {
    /// A shown sketch's profile, already tested against the model in front of it.
    pub area: Option<String>,
    /// A datum point or axis within reach, drawn over everything.
    pub marker: Option<String>,
    /// The nearest plane square the ray meets and how far along, an Origin plane included.
    pub plane: Option<(String, f64)>,
    /// The face hit and how far along, by the feature that made it if any.
    pub face: Option<(Option<String>, f64)>,
}

/// The single click's order: the profile, a datum point or axis, a plane square nearer than the model (plane_pick),
/// then the hit face's owner, which stops there even with no owner, then a plane square off the model.
pub(super) fn step_to_open(u: Under) -> Option<String> {
    if u.area.is_some() {
        return u.area;
    }
    if u.marker.is_some() {
        return u.marker;
    }
    match (u.plane, u.face) {
        (Some((plane, t)), Some((_, m))) if t < m => Some(plane),
        (_, Some((owner, _))) => owner,
        (plane, None) => plane.map(|(id, _)| id),
    }
}

/// Whether the step can be opened from the view: in the document, before the rollback marker and not suppressed, as
/// the mesh may still show a build from before it changed.
pub(super) fn openable(doc: &Doc, id: &str) -> bool {
    let features = doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let end = doc.get("rollback").and_then(Value::as_u64).map_or(features.len(), |r| (r as usize).min(features.len()));
    features[..end].iter().any(|f| f.get("id").and_then(Value::as_str) == Some(id))
        && !crate::items::suppressed(doc, id)
}

/// The second click of a pair may open only when the first was a plain click that reached its release at the same
/// spot, not a drag or a press another handler took.
pub(super) fn pair_opens(first: Option<Point<Pixels>>, at: Point<Pixels>, click_count: usize, mods: Mods) -> bool {
    click_count >= 2 && !mods.ctrl && !mods.shift && first.is_some_and(|p| !Viewport::dragged(p, at))
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// The segment from `a` to `b` on screen, cut back to its part in front of the eye when one end is behind it.
fn segment_on_screen(a: Vec3, b: Vec3, project: &impl Fn(Vec3) -> Option<Vec2>) -> Option<(Vec2, Vec2)> {
    match (project(a), project(b)) {
        (Some(pa), Some(pb)) => Some((pa, pb)),
        (None, None) => None,
        (Some(pa), None) => Some((pa, project(last_seen(a, b, project))?)),
        (None, Some(pb)) => Some((project(last_seen(b, a, project))?, pb)),
    }
}

/// The point on the way from `seen` to `hidden` nearest `hidden` that still projects.
fn last_seen(seen: Vec3, hidden: Vec3, project: &impl Fn(Vec3) -> Option<Vec2>) -> Vec3 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        match project(seen.lerp(hidden, mid)) {
            Some(_) => lo = mid,
            None => hi = mid,
        }
    }
    seen.lerp(hidden, lo)
}

/// The datum point, axis or curve in space within reach of `cursor` on screen, the nearest. `half` is how far an axis
/// reaches from its origin either way.
pub(super) fn marker_at<'a>(
    marks: &'a [Mark],
    half: f64,
    cursor: Vec2,
    project: impl Fn(Vec3) -> Option<Vec2>,
) -> Option<&'a str> {
    marks
        .iter()
        .filter_map(|m| {
            let (gap, reach) = match m {
                Mark::Point { at, .. } => (project(at.as_vec3())?.distance(cursor), POINT_REACH),
                Mark::Axis { origin, dir, .. } => {
                    let ends = ((*origin - *dir * half).as_vec3(), (*origin + *dir * half).as_vec3());
                    let (a, b) = segment_on_screen(ends.0, ends.1, &project)?;
                    (segment_distance(cursor, a, b), AXIS_REACH)
                }
                Mark::Curve { lines, .. } => {
                    let pieces = lines.iter().flat_map(|l| l.windows(2));
                    let gaps = pieces.filter_map(|w| {
                        let (a, b) = segment_on_screen(w[0].as_vec3(), w[1].as_vec3(), &project)?;
                        Some(segment_distance(cursor, a, b))
                    });
                    (gaps.min_by(f32::total_cmp)?, AXIS_REACH)
                }
                Mark::Plane { .. } => return None,
            };
            (gap <= reach).then_some((m.id(), gap))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

impl Viewport {
    /// Whether a double click may open a step now: FC1 toolBusy and isChoiceOpen, so not while a sketch, a tool other
    /// than the ambient Move, an edge blend, a carry on, a press/pull, a reference image calibration, the tied edge
    /// menu or an Inspect or stress pick owns the click.
    pub(super) fn canvas_open_free(&self) -> bool {
        !self.sketching()
            && self.freeform.is_none()
            && self.running().is_none_or(|r| r.ambient)
            && self.carry_on.is_none()
            && self.blend.is_none()
            && self.blend_editing().is_none()
            && self.push.is_none()
            && self.ref_calibrating().is_none()
            && self.picking.choice.is_none()
            && !self.inspect_takes_click()
            && !self.stress_takes_click()
    }

    /// The step a double click at `position` opens, if any.
    pub(super) fn step_under(&mut self, position: Point<Pixels>) -> Option<String> {
        let area = match self.free_area_at(position) {
            Some(Pick::Area { sketch, .. }) => Some(sketch),
            _ => None,
        };
        let (o, d) = self.ray_at(position);
        let face = self.pick_ray(o, d).map(|h| {
            let owner = self.scene.bodies[h.body].owner(h.face).map(str::to_string);
            (owner, h.point.distance(o) as f64)
        });
        let marks = self.datum_marks();
        let (cursor, size, half) = (self.local(position), self.view_size(), self.datum_half());
        let marker = marker_at(&marks, half, cursor, |p| self.win.camera.pixel(p, size)).map(str::to_string);
        let plane = geom::plane_under(&marks, half, o, d).map(|(id, t)| (id.to_string(), t));
        let doc = self.doc()?;
        step_to_open(Under { area, marker, plane, face }).filter(|id| openable(doc, id))
    }

    pub(super) fn canvas_open(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(id) = self.step_under(position) {
            cx.emit(CanvasOpen { id });
        }
    }
}
