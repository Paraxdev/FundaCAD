//! FundaCAD 1's viewport double click (viewportWiring.ts onDoubleClick): a shown sketch's profile opens that sketch,
//! else the face under the pointer opens the feature that made it, else a datum there opens the datum. The shell
//! opens it as a History row double click does.

#[cfg(test)]
#[path = "canvas_open_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::*;

use super::datums::geom::{self, Mark};
use super::Viewport;
use crate::selection::Pick;

/// How near on screen a datum point or axis takes the pointer, FC1's marker size.
const POINT_REACH: f32 = 8.0;
const AXIS_REACH: f32 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasOpen {
    pub id: String,
}

impl EventEmitter<CanvasOpen> for Viewport {}

/// FC1's order: the profile first, then a hit face's owner, which stops there even with no owner, then a datum.
pub(super) fn step_to_open(
    area: Option<String>,
    face: Option<Option<String>>,
    datum: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if area.is_some() {
        return area;
    }
    match face {
        Some(owner) => owner,
        None => datum(),
    }
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// The datum under `cursor`: a point or axis drawn over everything within reach on screen, nearest first, else the
/// plane square the ray meets first. `half` is how far an axis and a square reach from their origin.
pub(super) fn datum_at<'a>(
    marks: &'a [Mark],
    half: f64,
    cursor: Vec2,
    project: impl Fn(Vec3) -> Option<Vec2>,
    origin: Vec3,
    dir: Vec3,
) -> Option<&'a str> {
    let near = marks
        .iter()
        .filter_map(|m| {
            let (gap, reach) = match m {
                Mark::Point { at, .. } => (project(at.as_vec3())?.distance(cursor), POINT_REACH),
                Mark::Axis { origin, dir, .. } => {
                    let a = project((*origin - *dir * half).as_vec3())?;
                    let b = project((*origin + *dir * half).as_vec3())?;
                    (segment_distance(cursor, a, b), AXIS_REACH)
                }
                Mark::Plane { .. } => return None,
            };
            (gap <= reach).then_some((m.id(), gap))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    near.map(|(id, _)| id).or_else(|| geom::plane_under(marks, half, origin, dir).map(|(id, _)| id))
}

impl Viewport {
    /// Whether a double click may open a step now: FC1 toolBusy, so not while a sketch, a tool other than the ambient
    /// Move, an edge blend, a carry on, a press/pull or an Inspect or stress pick owns the click.
    pub(super) fn canvas_open_free(&self) -> bool {
        !self.sketching()
            && self.running().is_none_or(|r| r.ambient)
            && self.carry_on.is_none()
            && self.blend.is_none()
            && self.blend_editing().is_none()
            && self.push.is_none()
            && !self.inspect_takes_click()
            && !self.stress_takes_click()
    }

    /// The step a double click at `position` opens, if any, as the document holds it.
    pub(super) fn step_under(&mut self, position: Point<Pixels>) -> Option<String> {
        let area = match self.free_area_at(position) {
            Some(Pick::Area { sketch, .. }) => Some(sketch),
            _ => None,
        };
        let (o, d) = self.ray_at(position);
        let face = self.pick_ray(o, d).map(|h| self.scene.bodies[h.body].owner(h.face).map(str::to_string));
        let doc = self.doc()?;
        let datum = || {
            let marks: Vec<Mark> =
                self.datum_marks().into_iter().filter(|m| crate::tools::feature(doc, m.id()).is_some()).collect();
            let (cursor, size) = (self.local(position), self.view_size());
            datum_at(&marks, self.datum_half(), cursor, |p| self.camera.pixel(p, size), o, d).map(str::to_string)
        };
        step_to_open(area, face, datum).filter(|id| crate::tools::feature(doc, id).is_some())
    }

    pub(super) fn canvas_open(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(id) = self.step_under(position) {
            cx.emit(CanvasOpen { id });
        }
    }
}
