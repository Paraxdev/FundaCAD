//! Press/Pull on one cylinder or sphere face: a radial arrow on the face that resizes the round, FundaCAD 1's
//! pressPullTool.ts radial drag without its remove mode.

#[cfg(test)]
#[path = "radial_drag_tests.rs"]
mod tests;

use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use gpui::{Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::axis_handles::write;
use super::round_face::{self as rf, Fit};
use super::scene::SceneBody;
use super::Viewport;
use crate::edgedrag as ed;
use crate::items;
use crate::tools;

#[derive(Default)]
pub(super) struct Radial {
    /// The run the grab belongs to.
    feature: String,
    cache: FitCache,
    /// The radius before the press-pull, by feature and face, read once while the mesh shows the document. None when
    /// a later step left the face elsewhere or of another size.
    base: RefCell<Option<(String, Option<f64>)>>,
    grab: Option<Grab>,
    hot: bool,
}

struct Grab {
    /// The arrow's line at the press, held still while it is dragged.
    anchor: Vec3,
    out: Vec3,
    from: f64,
    delta: f64,
    last: f64,
    frame: RoundFrame,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RoundFrame {
    pub fit: Fit,
    /// The face's radius before the press-pull.
    pub base: f64,
    /// Where the arrow stands: on the face as it is now, along the selector point's radial.
    pub anchor: DVec3,
    pub out: DVec3,
    pub delta: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundSize {
    pub base: f64,
    pub solid_inside: bool,
    pub full: bool,
}

/// One fit kept by the face's key and the mesh it was read from, so a frame does not walk the mesh again.
#[derive(Default)]
pub(super) struct FitCache(RefCell<Option<(String, usize, Option<Fit>)>>);

impl FitCache {
    pub fn get(&self, key: &str, mesh: usize, read: impl FnOnce() -> Option<Fit>) -> Option<Fit> {
        if let Some(hit) = self.0.borrow().as_ref().filter(|c| c.0 == key && c.1 == mesh) {
            return hit.2;
        }
        let fit = read();
        self.0.replace(Some((key.to_owned(), mesh, fit)));
        fit
    }
}

fn set(f: &Value, key: &str) -> bool {
    f.get(key).is_some_and(|v| !v.is_null())
}

/// The face's selector point and body for a press-pull the radial drag can take, None for a taper, a mode or way
/// other than the plain one, an up to, a distance bound to a parameter or several faces.
pub(super) fn eligible(f: &Value) -> Option<(DVec3, String)> {
    if f.get("type")?.as_str()? != "press-pull" {
        return None;
    }
    let taper = f.get("taper").filter(|v| !v.is_null()).map(|v| v.as_f64().filter(|t| *t == 0.0));
    let plain = |key: &str, value: &str| f.get(key).is_none_or(|v| v.is_null() || v.as_str() == Some(value));
    if taper.is_some_and(|t| t.is_none())
        || !plain("mode", "auto")
        || !plain("direction", "normal")
        || ["upTo", "upToPlane", "upToPoint"].iter().any(|k| set(f, k))
        || f.get("distance").is_some_and(|d| !d.is_number())
    {
        return None;
    }
    let face = match f.get("face")? {
        Value::Array(a) if a.len() == 1 => &a[0],
        Value::Array(_) => return None,
        one => one,
    };
    let p = face.get("point")?.as_array()?;
    let point = DVec3::new(p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?);
    let body = face.get("body").or_else(|| f.get("body"))?.as_str()?;
    Some((point, body.to_owned()))
}

/// Whether a step after `push` scales `body`, so its rounds no longer grow by the distance a push has.
fn scaled_after(doc: &tools::Doc, push: &str, body: &str) -> bool {
    let later = items::reached(doc).iter().skip_while(|f| f["id"] != push);
    let on = |f: &Value| f["bodies"].as_array().is_none_or(|b| b.is_empty() || b.iter().any(|b| b == body));
    later
        .filter(|f| f["type"] == "scale" && on(f))
        .any(|f| !items::suppressed(doc, f["id"].as_str().unwrap_or_default()))
}

fn point_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
    let n = (b - a).cross(c - a);
    let segment = |x: Vec3, y: Vec3| {
        let t = ((p - x).dot(y - x) / (y - x).length_squared().max(1e-20)).clamp(0.0, 1.0);
        p.distance(x + (y - x) * t)
    };
    let inside = [(a, b), (b, c), (c, a)].iter().all(|(x, y)| (*y - *x).cross(p - *x).dot(n) >= 0.0);
    if inside && n.length_squared() > 1e-20 {
        return (p - a).dot(n).abs() / n.length();
    }
    segment(a, b).min(segment(b, c)).min(segment(c, a))
}

/// The face of `body` nearest `at`, or among those `owner` made, when it made any, the one standing `distance` off
/// `at`. A push moves its face that far whether it is flat or round, while the walls a flat push raises sit as close as
/// the part is thin, so the nearest owned face of a thin wall's cap is a round wall and not the cap.
fn nearest_face(body: &SceneBody, owner: &str, at: Vec3, distance: f32) -> Option<u32> {
    let face_of = |t: &[u32]| body.vertices[t[0] as usize].face;
    let owned = body.indices.chunks_exact(3).any(|t| body.owner(face_of(t)) == Some(owner));
    let mut nearest: std::collections::HashMap<u32, f32> = Default::default();
    for t in body.indices.chunks_exact(3).filter(|t| !owned || body.owner(face_of(t)) == Some(owner)) {
        let d = point_triangle(at, [t[0], t[1], t[2]].map(|i| body.vertices[i as usize].position()));
        let e = nearest.entry(face_of(t)).or_insert(f32::INFINITY);
        *e = e.min(d);
    }
    let off = |d: f32| if owned { (d - distance.abs()).abs() } else { d };
    nearest.into_iter().min_by(|x, y| off(x.1).total_cmp(&off(y.1)).then(x.0.cmp(&y.0))).map(|(face, _)| face)
}

pub(super) fn round_of(body: &SceneBody, owner: &str, at: DVec3, distance: f64) -> Option<Fit> {
    let face = nearest_face(body, owner, at.as_vec3(), distance as f32)?;
    round_on(body, face)
}

fn round_on(body: &SceneBody, face: u32) -> Option<Fit> {
    let (points, normals): (Vec<DVec3>, Vec<DVec3>) = body
        .vertices
        .iter()
        .filter(|v| v.face == face)
        .map(|v| (v.position().as_dvec3(), v.normal().as_dvec3()))
        .unzip();
    rf::fit(&points, &normals)
}

fn grown(fit: Fit, distance: f64) -> f64 {
    if fit.solid_inside {
        distance
    } else {
        -distance
    }
}

/// The arrow for a fit and the face's selector point, with the press-pull's `distance` applied.
pub(super) fn frame_of(fit: Fit, point: DVec3, distance: f64, base: Option<f64>) -> Option<RoundFrame> {
    let out = rf::radial_at(fit.round, point)?;
    let base = base.unwrap_or_else(|| rf::base_radius(fit.round, point));
    let delta = grown(fit, distance);
    let anchor = rf::hub(fit.round, point) + out * (base + delta).max(0.0);
    Some(RoundFrame { fit, base, anchor, out, delta })
}

impl Viewport {
    /// The radial arrow of a bore points opposite the face normal. Fit once per selection
    /// so the idle and running tools agree about which side to grab.
    pub(super) fn selected_round(&self, body: &SceneBody, face: u32, at: Vec3) -> Option<RoundFrame> {
        let mesh = std::sync::Arc::as_ptr(&body.source) as usize;
        let key = format!("picked:{}:{face}", self.win.scene_revision);
        let fit = self.radial.cache.get(&key, mesh, || round_on(body, face))?;
        frame_of(fit, at.as_dvec3(), 0., rf::exact_base(fit, at.as_dvec3(), 0.))
    }

    fn ours_radial(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.feature == self.radial.feature)
    }

    pub(super) fn radial_frame(&self) -> Option<RoundFrame> {
        let Some(tool) = self.tool.as_ref() else {
            self.radial.base.take();
            return None;
        };
        if self.sketch.is_some() || tool.arm.is_some() {
            return None;
        }
        let doc = self.doc()?;
        let f = tools::feature(doc, &tool.feature)?;
        let (point, id) = eligible(f).filter(|(_, body)| !scaled_after(doc, &tool.feature, body))?;
        let body = self.scene.bodies.iter().find(|b| b.source.id == id)?;
        let mesh = std::sync::Arc::as_ptr(&body.source) as usize;
        let key = format!("{} {}", tool.feature, f.get("face")?);
        let distance = f.get("distance").and_then(Value::as_f64).unwrap_or(0.0);
        let fit = self.radial.cache.get(&key, mesh, || round_of(body, &tool.feature, point, distance))?;
        let mut base = self.radial.base.borrow_mut();
        if base.as_ref().is_none_or(|(of, _)| *of != key) {
            let shown = !self.building() && !self.tool_refused();
            *base = shown.then(|| (key, rf::exact_base(fit, point, grown(fit, distance))));
        }
        match base.as_ref() {
            Some((_, None)) => None,
            read => frame_of(fit, point, distance, read.and_then(|(_, r)| *r)),
        }
    }

    /// A Press/Pull on a round face only resizes it, as pressPullTool.ts `resizing`: no normal arrow, follow or T, and a Ctrl-click face ends it.
    pub fn round_push(&self) -> bool {
        self.radial_frame().is_some()
    }

    pub fn radial_size(&self) -> Option<RoundSize> {
        let f = self.radial_frame()?;
        Some(RoundSize { base: f.base, solid_inside: f.fit.solid_inside, full: f.fit.full })
    }

    fn radial_over(&self, f: &RoundFrame, position: Point<Pixels>) -> bool {
        let anchor = f.anchor.as_vec3();
        self.face_handle_px(anchor, f.out.as_vec3()).is_some_and(|(root, tip)| {
            super::gizmo::parts::push_reach(root, tip, self.local(position), self.handle_scale(anchor)) <= 0.
        })
    }

    fn radial_travel(&self, anchor: Vec3, out: Vec3, position: Point<Pixels>) -> Option<f64> {
        self.push_travel(anchor, out, position).map(f64::from)
    }

    pub(super) fn radial_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(frame) = self.radial_frame().filter(|f| self.radial_over(f, position)) else { return false };
        let (anchor, out) = (frame.anchor.as_vec3(), frame.out.as_vec3());
        let Some(from) = self.radial_travel(anchor, out, position) else { return false };
        let Some(tool) = self.tool.as_ref() else { return false };
        let last = rf::radial_resize(frame.base, frame.delta, frame.fit.solid_inside).distance;
        self.radial.feature = tool.feature.clone();
        self.radial.grab = Some(Grab { anchor, out, from, delta: frame.delta, last, frame });
        self.radial.hot = true;
        self.hover = None;
        cx.notify();
        true
    }

    /// Drags a held arrow, else lights it under the cursor. True when it took the move.
    pub(super) fn radial_move(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.radial.grab.as_ref().filter(|_| self.ours_radial()) else {
            let hot = self.radial_frame().is_some_and(|f| self.radial_over(&f, position));
            if hot != self.radial.hot {
                self.radial.hot = hot;
                cx.notify();
            }
            return false;
        };
        let Some(now) = self.radial_travel(g.anchor, g.out, position) else { return true };
        let RoundFrame { fit, base, .. } = g.frame;
        let limit = ed::drag_limit(Some(f64::from(self.radius) * 2.0));
        let delta = (g.delta + now - g.from).min(limit);
        let delta = rf::follow_size(base, g.delta, delta, self.mm_per_px(g.anchor), fine, fit.full);
        let distance = (rf::radial_resize(base, delta, fit.solid_inside).distance * 1e6).round() / 1e6;
        let Some(g) = self.radial.grab.as_mut().filter(|g| g.last != distance) else { return true };
        g.last = distance;
        let written = self.run_edit(|r, d| write(d, &r.feature, |f| with_distance(f, distance)), cx);
        if let Some(Err(why)) = written {
            self.say(why, cx);
        }
        true
    }

    pub(super) fn radial_release(&mut self, cx: &mut Context<Self>) -> bool {
        if self.radial.grab.take().is_none() {
            return false;
        }
        self.depth_let_go(cx);
        cx.notify();
        true
    }

    pub(super) fn radial_held(&self) -> bool {
        self.radial.grab.is_some() && self.ours_radial()
    }

    pub(super) fn radial_cursor(&self) -> Option<CursorStyle> {
        match (self.radial_held(), self.radial.hot && self.radial_frame().is_some()) {
            (true, _) => Some(CursorStyle::ClosedHand),
            (false, true) => Some(CursorStyle::OpenHand),
            _ => None,
        }
    }

    /// The radial arrow, lit while hovered or held and in `cut` while the build refuses the resize.
    pub(super) fn paint_radial(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some(f) = self.radial_frame() else { return };
        let color = match (self.tool_refused(), self.radial.hot) {
            (true, _) => cut,
            (false, true) => hot,
            (false, false) => idle,
        };
        let at = f.anchor.as_vec3();
        let Some((a, k)) = self.face_handle_px(at, f.out.as_vec3()) else { return };
        let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        super::gizmo::drag_handle(
            window,
            super::gizmo::HandleKind::Round,
            [a + o, k + o],
            self.handle_scale(at),
            [color, bg],
        );
    }
}

fn with_distance(f: &Value, distance: f64) -> Value {
    let mut f = f.clone();
    if let Some(o) = f.as_object_mut() {
        o.insert("distance".into(), json!(distance));
    }
    f
}
