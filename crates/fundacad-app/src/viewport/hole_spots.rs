//! A running Hole's spots on its face, FundaCAD 1's holeTool.ts: a ring at each one, dragged along the face, and the
//! first one's place read and set from the face centre.

#[cfg(test)]
#[path = "hole_spots_tests.rs"]
mod tests;

use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use gpui::{point, px, Context, CursorStyle, Hsla, MouseMoveEvent, PathBuilder, Pixels, Point, Window};
use serde_json::{json, Value};

use super::gizmo::free::{loose, view_plane_point};
use super::gizmo::Kind;
use super::sweep_outline::Ring;
use super::Viewport;
use crate::selection::Pick;
use crate::tools;

const RING_SEGMENTS: usize = 48;
/// The least a spot can be grabbed or dropped from, so a small hole is still a target.
const REACH_PX: f64 = 8.0;

/// Where a hole's spots are measured from: the centre of its face and the face's own directions, as a sketch on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FaceFrame {
    pub centre: DVec3,
    pub normal: DVec3,
    pub x: DVec3,
    pub y: DVec3,
}

impl FaceFrame {
    pub fn offset(&self, p: DVec3) -> [f64; 2] {
        [(p - self.centre).dot(self.x), (p - self.centre).dot(self.y)]
    }

    /// `p` moved along the face to `offset` from the centre.
    pub fn moved(&self, p: DVec3, offset: [f64; 2]) -> DVec3 {
        let [x, y] = self.offset(p);
        p + self.x * (offset[0] - x) + self.y * (offset[1] - y)
    }
}

#[derive(Default)]
pub(super) struct HoleSpots {
    frame: RefCell<Option<Known>>,
    /// The frames of the spots on a curved face, by the step, the spot and the body's mesh, from before a hole was
    /// cut there.
    pub(super) round: RefCell<(String, Vec<(DVec3, usize, FaceFrame)>)>,
    grab: Option<Grab>,
    hot: Option<usize>,
}

struct Known {
    key: String,
    mesh: usize,
    frame: Option<FaceFrame>,
}

struct Grab {
    feature: String,
    index: usize,
    press: Point<Pixels>,
    /// Where the spot stood, and where on its plane the press fell.
    from: DVec3,
    on: Vec3,
    frame: FaceFrame,
    /// The body and the curved face the spot slides over.
    round: Option<(usize, u32)>,
    moved: bool,
}

fn area_and_centroid(points: &[DVec3], normal: DVec3) -> Option<(f64, DVec3)> {
    let o = *points.first()?;
    let (mut area, mut sum) = (0.0, DVec3::ZERO);
    for w in points[1..].windows(2) {
        let a = (w[0] - o).cross(w[1] - o).dot(normal) / 2.0;
        area += a;
        sum += (w[0] - o + w[1] - o) / 3.0 * a;
    }
    (area.abs() > 1e-9).then(|| (area.abs(), o + sum / area))
}

/// The frame of the face with these edge rings, its centre taken from the outer ring alone, so the holes in the face
/// do not shift what they are measured from.
pub(super) fn frame_of(rings: &[Ring], normal: Vec3) -> Option<FaceFrame> {
    let n = normal.as_dvec3().try_normalize()?;
    let (_, centre) =
        rings.iter().filter_map(|r| area_and_centroid(&r.points, n)).max_by(|a, b| a.0.total_cmp(&b.0))?;
    let x = tools::face_x(n);
    Some(FaceFrame { centre, normal: n, x, y: n.cross(x) })
}

fn spot(entry: &Value) -> Option<DVec3> {
    let p: Vec<f64> = entry.as_array()?.iter().filter_map(Value::as_f64).collect();
    <[f64; 3]>::try_from(p).ok().map(DVec3::from_array)
}

fn entry(p: DVec3) -> Value {
    json!(p.to_array().map(|c| (c * 1e4).round() / 1e4 + 0.0))
}

fn snap(v: f64, step: f64) -> f64 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

impl Viewport {
    /// The running hole on a face, while its spots can be moved.
    fn hole_run(&self) -> Option<&Value> {
        let tool = self.tool.as_ref()?;
        if self.sketch.is_some() || tool.arm.is_some_and(|a| a != tools::build::HOLE_POINTS) {
            return None;
        }
        let f = tools::feature(self.doc()?, &tool.feature)?;
        (f.get("type")?.as_str()? == "hole" && f.get("face")?.is_object()).then_some(f)
    }

    fn hole_spots(&self) -> Vec<DVec3> {
        let points = self.hole_run().and_then(|f| f.get("points")).and_then(Value::as_array);
        points.into_iter().flatten().map(|e| spot(e).unwrap_or(DVec3::NAN)).collect()
    }

    /// Tells one mesh of a body from the next.
    fn mesh_of(&self, body: &str) -> Option<usize> {
        let i = self.scene.body_index(body)?;
        Some(std::sync::Arc::as_ptr(&self.scene.bodies[i].source) as usize)
    }

    fn hole_frame(&self) -> Option<FaceFrame> {
        let face = self.hole_run()?.get("face")?;
        let tool = self.tool.as_ref()?;
        let key = format!("{} {face}", tool.feature);
        let mesh = face.get("body").and_then(Value::as_str).and_then(|b| self.mesh_of(b));
        let known = self.hole.frame.borrow().as_ref().filter(|k| k.key == key).map(|k| (k.mesh, k.frame));
        let kept = known.and_then(|k| k.1);
        let Some(mesh) = mesh else { return kept };
        // Once the picks are done the mesh has the holes cut, one over the rim would move the centre.
        if known.is_some_and(|(m, _)| m == mesh) || (known.is_some() && tool.arm.is_none()) {
            return kept;
        }
        let frame = match super::resolve::resolve(&self.scene, &[], face) {
            Some(Pick::Face { normal, .. }) => {
                let normal = Vec3::from(normal);
                self.face_rings(face, normal).and_then(|rings| frame_of(&rings, normal))
            }
            _ => kept,
        };
        self.hole.frame.replace(Some(Known { key, mesh, frame }));
        frame
    }

    /// The body and the curved face the spots lie on, while the picks show it without its holes.
    fn hole_round(&self) -> Option<(usize, u32)> {
        let armed = self.tool.as_ref()?.arm.is_some();
        let face = self.hole_run()?.get("face").filter(|_| armed && self.hole_frame().is_none())?;
        match super::resolve::resolve(&self.scene, &[], face)? {
            Pick::Face { body, face, .. } => Some((self.scene.body_index(&body)?, face)),
            _ => None,
        }
    }

    /// The frame the hole at `p` stands in: its flat face's, or the one of the curved face right there.
    fn spot_frame(&self, p: DVec3) -> Option<FaceFrame> {
        if let Some(flat) = self.hole_frame() {
            return Some(flat);
        }
        let tool = self.tool.as_ref()?;
        let step = &tool.feature;
        let mut known = self.hole.round.borrow_mut();
        if known.0 != *step {
            *known = (step.clone(), Vec::new());
        }
        let found = known.1.iter().position(|(at, ..)| *at == p);
        let kept = found.map(|i| known.1[i].2);
        let body = self.hole_run()?.get("face")?.get("body")?;
        let Some(mesh) = body.as_str().and_then(|b| self.mesh_of(b)) else { return kept };
        // A step reopened from History still shows its body drilled until the rolled back one is built.
        if found.is_some_and(|i| known.1[i].1 == mesh || tool.arm.is_none() || self.building()) {
            return kept;
        }
        let on = json!({"kind": "face", "by": "nearest", "body": body, "point": p.to_array()});
        let Some(Pick::Face { normal, .. }) = super::resolve::resolve(&self.scene, &[], &on) else { return kept };
        let Some(normal) = Vec3::from(normal).as_dvec3().try_normalize() else { return kept };
        let x = tools::face_x(normal);
        let frame = FaceFrame { centre: p, normal, x, y: normal.cross(x) };
        match found {
            Some(i) => known.1[i] = (p, mesh, frame),
            None => known.1.push((p, mesh, frame)),
        }
        Some(frame)
    }

    /// The first spot's X and Y from the face centre.
    pub fn hole_offset(&self) -> Option<[f64; 2]> {
        let first = self.hole_spots().first().copied().filter(|p| p.is_finite())?;
        Some(self.hole_frame()?.offset(first))
    }

    pub fn set_hole_offset(&mut self, axis: usize, value: f64, cx: &mut Context<Self>) -> Result<(), String> {
        let (Some(mut offset), Some(frame)) = (self.hole_offset(), self.hole_frame()) else { return Ok(()) };
        offset[axis] = value;
        self.put_hole_spot(0, |p| frame.moved(p, offset), cx)
    }

    /// Moves the first spot to the centre of the face.
    pub fn centre_hole(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(frame) = self.hole_frame() else { return Ok(()) };
        self.put_hole_spot(0, |p| frame.moved(p, [0.0; 2]), cx)
    }

    fn put_hole_spot(
        &mut self,
        index: usize,
        to: impl FnOnce(DVec3) -> DVec3,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(p) = self.hole_spots().get(index).copied().filter(|p| p.is_finite()) else { return Ok(()) };
        let next = entry(to(p));
        self.run_edit(|r, d| tools::put_entry(d, &r.feature, "points", index, next), cx).unwrap_or(Ok(()))
    }

    /// How far from a spot a press still takes it: its hole, at least 8 pixels.
    pub(super) fn hole_reach(&self, f: &Value) -> f64 {
        let px = f64::from(self.win.camera.per_pixel(self.win.bounds.size.height.as_f32()));
        (crate::inspector::hole_diameter(f) / 2.0).max(px * REACH_PX)
    }

    fn hole_spot_at(&self, position: Point<Pixels>) -> Option<(usize, DVec3, Vec3)> {
        let reach = self.hole_reach(self.hole_run()?);
        if self.hole_frame().is_none() {
            self.hole_round()?;
        }
        let (o, d) = self.ray_at(position);
        let near = |(i, p): (usize, DVec3)| {
            let on = view_plane_point(o, d, p.as_vec3(), self.spot_frame(p)?.normal.as_vec3())?;
            Some((i, p, on, on.as_dvec3().distance(p)))
        };
        let spots = self.hole_spots();
        let near = spots.into_iter().enumerate().filter(|(_, p)| p.is_finite()).filter_map(near);
        let (i, p, on, _) = near.filter(|n| n.3 <= reach).min_by(|a, b| a.3.total_cmp(&b.3))?;
        self.sees(p.as_vec3()).then_some((i, p, on))
    }

    /// Holds the spot under a press. The press itself goes on as a click, which drops the spot unless it is dragged.
    pub(super) fn hole_press(&mut self, position: Point<Pixels>) {
        self.hole.grab = None;
        let Some((index, from, on)) = self.hole_spot_at(position) else { return };
        let Some(frame) = self.spot_frame(from) else { return };
        let round = self.hole_round();
        let Some(feature) = self.tool.as_ref().map(|t| t.feature.clone()) else { return };
        self.hole.hot = Some(index);
        self.hole.grab = Some(Grab { feature, index, press: position, from, on, frame, round, moved: false });
    }

    /// Drags the held spot along the face, else lights the one under the cursor. True when it took the move.
    pub(super) fn hole_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if e.pressed_button != Some(gpui::MouseButton::Left) || !self.hole_held() {
            self.hole.grab = None;
            let hot = match self.nav.is_some() {
                true => None,
                false => self.hole_spot_at(e.position).map(|s| s.0),
            };
            if hot != self.hole.hot {
                self.hole.hot = hot;
                cx.notify();
            }
            return false;
        }
        let Some(g) = self.hole.grab.as_mut() else { return false };
        if !g.moved {
            if !Self::dragged(g.press, e.position) {
                return true;
            }
            g.moved = true;
            self.picking.pressed = None;
            self.picking.double = false;
            self.hover = None;
        }
        let (index, from, on, frame, round) = (g.index, g.from, g.on, g.frame, g.round);
        let (o, d) = self.ray_at(e.position);
        if let Some(face) = round {
            if let Some(hit) = self.pick_ray(o, d).filter(|h| (h.body, h.face) == face) {
                if let Err(why) = self.put_hole_spot(index, |_| hit.point.as_dvec3(), cx) {
                    self.say(why, cx);
                }
            }
            return true;
        }
        let Some(now) = view_plane_point(o, d, from.as_vec3(), frame.normal.as_vec3()) else { return true };
        let step = match loose(&e.modifiers) {
            true => 0.0,
            false => super::gizmo::feel::step(Kind::Move, self.world_per_px(from.as_vec3()).unwrap_or(0.1), false),
        };
        let offset = frame.offset(from + (now - on).as_dvec3()).map(|v| snap(v, step));
        if let Err(why) = self.put_hole_spot(index, |_| frame.moved(from, offset), cx) {
            self.say(why, cx);
        }
        true
    }

    /// Lets the held spot go, true when it was dragged and the press is no click.
    pub(super) fn hole_release(&mut self, cx: &mut Context<Self>) -> bool {
        let dragged = self.hole_held() && self.hole.grab.as_ref().is_some_and(|g| g.moved);
        self.hole.grab = None;
        cx.notify();
        dragged
    }

    /// Esc during a drag puts the spot back and keeps the tool.
    pub(super) fn hole_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let held = self.hole_held();
        let Some(g) = self.hole.grab.take().filter(|g| held && g.moved) else { return false };
        if let Err(why) = self.put_hole_spot(g.index, |_| g.from, cx) {
            self.say(why, cx);
        }
        true
    }

    fn hole_held(&self) -> bool {
        let id = self.hole_run().and(self.tool.as_ref()).map(|t| &t.feature);
        self.hole.grab.as_ref().is_some_and(|g| Some(&g.feature) == id)
    }

    pub(super) fn hole_cursor(&self) -> Option<CursorStyle> {
        self.hole_run()?;
        match self.hole_held() {
            true => Some(CursorStyle::ClosedHand),
            false => self.hole.hot.map(|_| CursorStyle::OpenHand),
        }
    }

    /// A ring as wide as the hole at each spot, faint where the model hides it.
    pub(super) fn paint_holes(&self, [idle, hot, bg]: [Hsla; 3], window: &mut Window) {
        let Some(f) = self.hole_run() else { return };
        let radius = crate::inspector::hole_diameter(f) / 2.0;
        for (i, p) in self.hole_spots().into_iter().enumerate().filter(|(_, p)| p.is_finite()) {
            let Some(frame) = self.spot_frame(p) else { continue };
            let at = |k: usize| {
                let (s, c) = (k as f64 / RING_SEGMENTS as f64 * std::f64::consts::TAU).sin_cos();
                let q = self.to_screen((p + frame.x * (c * radius) + frame.y * (s * radius)).as_vec3())?;
                Some(Vec2::new(q.x.as_f32(), q.y.as_f32()))
            };
            let Some(ring) = (0..=RING_SEGMENTS).map(at).collect::<Option<Vec<_>>>() else { continue };
            let lit = self.hole.hot == Some(i);
            let alpha = if self.sees(p.as_vec3()) { 1.0 } else { 0.35 };
            stroke(window, &ring, 4.0, bg.opacity(0.7 * alpha));
            stroke(window, &ring, if lit { 2.5 } else { 1.75 }, if lit { hot } else { idle }.opacity(alpha));
        }
    }
}

fn stroke(window: &mut Window, pts: &[Vec2], width: f32, color: Hsla) {
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(point(px(pts[0].x), px(pts[0].y)));
    for v in &pts[1..] {
        b.line_to(point(px(v.x), px(v.y)));
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}
