//! Drag handles over the view for a running Move or pattern: arrows slide a move or set a pattern's spacing, Move's
//! rings turn it, a circular pattern's arrows choose the axis and sweep its angle. Split, Draft and Offset Face get
//! one arrow along their plane or face normal for the offset, the angle and the distance.

#[cfg(test)]
#[path = "gizmo_tests.rs"]
mod tests;

#[path = "gizmo_feel.rs"]
pub mod feel;

use glam::{DQuat, DVec3, EulerRot, Vec2, Vec3};
use gpui::{point, px, Context, Hsla, MouseMoveEvent, PathBuilder, Pixels, Point, Window};
use serde_json::{json, Value};

use super::Viewport;
use crate::tools;

const RING_STEPS: usize = 48;
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
const NAMES: [&str; 3] = ["X", "Y", "Z"];
/// Degrees a turn snaps to, Shift makes it 1.
const TURN_STEP: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Move,
    Linear,
    Rect,
    Circular,
    /// One arrow along a plane or face normal: a split's offset, a draft's angle, a face offset's distance.
    Split,
    Draft,
    OffsetFace,
}

impl Kind {
    pub fn along_normal(self) -> bool {
        matches!(self, Kind::Split | Kind::Draft | Kind::OffsetFace)
    }
}

/// FundaCAD 1's draftTool limit, past it the faces fold over.
const MAX_DRAFT: f64 = 60.0;
/// Degrees a draft drag snaps to, Shift makes it a tenth.
const DRAFT_STEP: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    Arrow(usize),
    Ring(usize),
}

#[derive(Default)]
pub struct Gizmo {
    key: String,
    pivot: Vec3,
    hover: Option<Handle>,
    drag: Option<Drag>,
    /// For the kinds along a normal: the normal, and a draft's height above its neutral plane.
    normal: Vec3,
    lever: f32,
    /// The draft axis `lever` was taken for.
    lever_axis: Option<String>,
}

struct Drag {
    handle: Handle,
    start: Value,
    at: Vec3,
    last: f64,
    travel: f64,
}

/// None too when a value the handles drag is bound to a parameter, a drag would write a number over the name.
pub fn kind(f: &Value) -> Option<Kind> {
    let (kind, keys): (Kind, &[&str]) = match f.get("type")?.as_str()? {
        "move" | "duplicate" => (Kind::Move, &["dx", "dy", "dz", "rx", "ry", "rz"]),
        "patternLinear" => (Kind::Linear, &["spacing"]),
        "patternRect" => (Kind::Rect, &["spacingX", "spacingY"]),
        "patternCircular" => (Kind::Circular, &["angle"]),
        // A split on a datum plane goes where the datum goes, the inspector shows it no offset either.
        "split" if f.get("planeId").and_then(Value::as_str).is_none_or(str::is_empty) => (Kind::Split, &["offset"]),
        "draft" => (Kind::Draft, &["angle"]),
        "offsetFace" => (Kind::OffsetFace, &["distance"]),
        _ => return None,
    };
    let bound = keys.iter().any(|k| f.get(*k).is_some_and(|v| !v.is_null() && !v.is_number()));
    (!bound).then_some(kind)
}

/// A linear pattern's arrow for another axis turns the pattern to it, one body length apart along it as it opens.
pub fn linear_axis(f: &Value, k: usize, extent: Option<([f32; 3], [f32; 3])>) -> Value {
    let mut out = f.clone();
    if f.get("axis").and_then(Value::as_str) == Some(NAMES[k]) {
        return out;
    }
    let span = extent.map(|(lo, hi)| clean(f64::from(hi[k] - lo[k]))).filter(|s| *s > 1e-6);
    out["axis"] = json!(NAMES[k]);
    out["spacing"] = json!(span.unwrap_or(20.0));
    out
}

pub fn handles(kind: Kind) -> Vec<Handle> {
    let arrows = if kind == Kind::Rect { 2 } else { 3 };
    let mut out: Vec<Handle> = (0..arrows).map(Handle::Arrow).collect();
    if kind == Kind::Move {
        out.extend((0..3).map(Handle::Ring));
    }
    out
}

fn num(f: &Value, key: &str) -> f64 {
    f.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn clean(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

/// A move's turn and how far its pivot travels. The kernel turns about the world origin (Rx Ry Rz) and then
/// translates, so a turn about `pivot` carries pivot - R pivot in its d.
pub fn decompose(f: &Value, pivot: DVec3) -> (DQuat, DVec3) {
    let r = |k| num(f, k).to_radians();
    let rot = DQuat::from_euler(EulerRot::XYZ, r("rx"), r("ry"), r("rz"));
    let d = DVec3::new(num(f, "dx"), num(f, "dy"), num(f, "dz"));
    (rot, d + rot * pivot - pivot)
}

pub fn compose(f: &mut Value, pivot: DVec3, rot: DQuat, travel: DVec3) {
    let (x, y, z) = rot.to_euler(EulerRot::XYZ);
    let d = travel + pivot - rot * pivot;
    for (k, v) in [("dx", d.x), ("dy", d.y), ("dz", d.z)] {
        f[k] = json!(clean(v));
    }
    for (k, v) in [("rx", x), ("ry", y), ("rz", z)] {
        f[k] = json!(clean(v.to_degrees()));
    }
}

fn snap(v: f64, step: f64) -> f64 {
    clean((v / step).round() * step)
}

/// The line a circular pattern turns about, None when it follows a picked edge.
pub fn turn_line(f: &Value) -> Option<(Vec3, Vec3)> {
    if f.get("axisRef").is_some() {
        return None;
    }
    match f.get("axis")? {
        Value::String(n) => NAMES.iter().position(|x| x == n).map(|k| (Vec3::ZERO, AXES[k])),
        Value::Object(o) => {
            let v = |k: &str| -> Option<Vec3> {
                let a: Vec<f32> = o.get(k)?.as_array()?.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
                (a.len() == 3).then(|| Vec3::new(a[0], a[1], a[2]))
            };
            Some((v("origin")?, v("dir")?.try_normalize()?))
        }
        _ => None,
    }
}

/// Where the handles sit: on the moved pivot for a move, on the turn line beside the sources for a circular pattern.
pub fn anchor(kind: Kind, f: &Value, pivot: Vec3) -> Vec3 {
    match kind {
        Kind::Move => (pivot.as_dvec3() + decompose(f, pivot.as_dvec3()).1).as_vec3(),
        Kind::Circular => match turn_line(f) {
            Some((o, d)) => o + d * (pivot - o).dot(d),
            None => pivot,
        },
        _ => pivot,
    }
}

/// The pivot whose box centre `centre` is now: a move's pivot is where the sources stood before it.
pub fn pivot_of(kind: Kind, f: &Value, centre: Vec3) -> Vec3 {
    if kind != Kind::Move {
        return centre;
    }
    let r = |k| num(f, k).to_radians();
    let rot = DQuat::from_euler(EulerRot::XYZ, r("rx"), r("ry"), r("rz"));
    let d = DVec3::new(num(f, "dx"), num(f, "dy"), num(f, "dz"));
    (rot.inverse() * (centre.as_dvec3() - d)).as_vec3()
}

/// The world polylines of each handle, sized for `world_per_px`.
pub fn outline(kind: Kind, at: Vec3, world_per_px: f32) -> Vec<(Handle, Vec<Vec3>)> {
    handles(kind)
        .into_iter()
        .map(|h| {
            let line = match h {
                Handle::Arrow(k) => vec![at, at + AXES[k] * feel::arrow(kind).length * world_per_px],
                Handle::Ring(k) => {
                    let (u, v) = (AXES[(k + 1) % 3], AXES[(k + 2) % 3]);
                    let r = feel::RING * world_per_px;
                    (0..=RING_STEPS)
                        .map(|i| {
                            let a = i as f32 / RING_STEPS as f32 * std::f32::consts::TAU;
                            at + (u * a.cos() + v * a.sin()) * r
                        })
                        .collect()
                }
            };
            (h, line)
        })
        .collect()
}

fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// The handle nearest `p` within the grab distance, arrows first when a ring crosses one.
pub fn hit(shapes: &[(Handle, Vec<Vec2>)], p: Vec2) -> Option<Handle> {
    let mut best: Option<(f32, Handle)> = None;
    for (h, line) in shapes {
        let d = line.windows(2).map(|w| to_segment(p, w[0], w[1])).fold(f32::INFINITY, f32::min);
        let d = if matches!(h, Handle::Arrow(_)) { d - 1.5 } else { d };
        if d <= feel::grab(*h) && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, *h));
        }
    }
    best.map(|(_, h)| h)
}

/// The feature after a drag of `travel` (a length along an arrow, degrees about a ring or a circular axis) from `start`.
pub fn dragged(kind: Kind, start: &Value, pivot: Vec3, handle: Handle, travel: f64, step: f64, fine: bool) -> Value {
    let mut f = start.clone();
    let turn = if fine { 1.0 } else { TURN_STEP };
    match (kind, handle) {
        (Kind::Move, Handle::Arrow(k)) => {
            let (rot, mut t) = decompose(start, pivot.as_dvec3());
            t[k] = snap(t[k] + travel, step);
            compose(&mut f, pivot.as_dvec3(), rot, t);
        }
        (Kind::Move, Handle::Ring(k)) => {
            let (rot, t) = decompose(start, pivot.as_dvec3());
            let by = DQuat::from_axis_angle(AXES[k].as_dvec3(), snap(travel, turn).to_radians());
            compose(&mut f, pivot.as_dvec3(), by * rot, t);
        }
        (Kind::Linear, Handle::Arrow(k)) => {
            f["axis"] = json!(NAMES[k]);
            f["spacing"] = json!(snap(num(start, "spacing") + travel, step));
        }
        (Kind::Rect, Handle::Arrow(k)) => {
            let field = if k == 0 { "spacingX" } else { "spacingY" };
            f[field] = json!(snap(num(start, field) + travel, step));
        }
        (Kind::Circular, Handle::Arrow(_)) => {
            f["angle"] = json!(snap(num(start, "angle") + travel, turn).clamp(-360.0, 360.0));
        }
        _ => {}
    }
    f
}

/// A circular pattern's arrow turns about its own axis: pressing another one switches to it, through the same point.
pub fn grabbed_axis(f: &Value, k: usize) -> Value {
    let mut out = f.clone();
    match turn_line(f) {
        Some((_, d)) if d.abs_diff_eq(AXES[k], 1e-4) => {}
        Some((o, _)) if o != Vec3::ZERO => {
            let r = |v: f32| ((v as f64) * 100.0).round() / 100.0 + 0.0;
            let dir: Vec<f64> = AXES[k].to_array().iter().map(|v| *v as f64).collect();
            out["axis"] = json!({"origin": [r(o.x), r(o.y), r(o.z)], "dir": dir});
        }
        _ => {
            out["axis"] = json!(NAMES[k]);
            if let Some(o) = out.as_object_mut() {
                o.remove("axisRef");
            }
        }
    }
    out
}

/// Degrees of `p` about the line through `at` along `axis`.
fn angle_at(p: Vec3, at: Vec3, axis: Vec3) -> f64 {
    let u = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    let e1 = (u - axis * u.dot(axis)).normalize();
    let e2 = axis.cross(e1);
    let r = p - at;
    (r.dot(e2) as f64).atan2(r.dot(e1) as f64).to_degrees()
}

/// The shortest way round, so a drag across the seam does not read as a near full turn back.
pub fn wrap(d: f64) -> f64 {
    let mut d = d % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    d
}

fn vec3(v: Option<&Value>) -> Option<Vec3> {
    let a: Vec<f32> = v?.as_array()?.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
    (a.len() == 3).then(|| Vec3::new(a[0], a[1], a[2]))
}

/// A split's plane before its offset, as a point on it and its unit normal, the frames the builder names.
pub fn split_plane(f: &Value) -> Option<(Vec3, Vec3)> {
    match f.get("plane") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => match n.as_str() {
            "XY" => Some((Vec3::ZERO, Vec3::Z)),
            "XZ" => Some((Vec3::ZERO, Vec3::NEG_Y)),
            "YZ" => Some((Vec3::ZERO, Vec3::X)),
            _ => None,
        },
        Some(p) => Some((vec3(p.get("origin"))?, vec3(p.get("normal"))?.try_normalize()?)),
    }
}

/// The builder's neutral plane sits at the body's low end along the pull axis, so this is how far the face point
/// stands above it.
pub fn draft_lever(point: Vec3, low: Vec3, axis: &str) -> f32 {
    let k = NAMES.iter().position(|n| *n == axis).unwrap_or(2);
    (point[k] - low[k]).abs()
}

/// draftMath: a face swung by `angle` degrees about a neutral line `lever` away moves this far along its normal.
/// The kernel tapers a positive angle inward along the pull axis, so the face moves against its normal.
pub fn draft_delta(angle: f64, lever: f32) -> f64 {
    if lever <= 1e-3 {
        return 0.0;
    }
    -angle.clamp(-MAX_DRAFT, MAX_DRAFT).to_radians().tan() * lever as f64
}

pub fn draft_angle(delta: f64, lever: f32) -> f64 {
    if lever <= 1e-3 || !delta.is_finite() {
        return 0.0;
    }
    (-delta).atan2(lever as f64).to_degrees().clamp(-MAX_DRAFT, MAX_DRAFT)
}

/// How far along the normal the arrow stands for the feature's value.
pub fn along(kind: Kind, f: &Value, lever: f32) -> f64 {
    match kind {
        Kind::Split => num(f, "offset"),
        Kind::OffsetFace => num(f, "distance"),
        Kind::Draft => draft_delta(num(f, "angle"), lever),
        _ => 0.0,
    }
}

/// The feature after a drag of `travel` along the normal from `start`.
pub fn pushed(kind: Kind, start: &Value, lever: f32, travel: f64, step: f64, fine: bool) -> Value {
    let mut f = start.clone();
    match kind {
        Kind::Split => {
            let v = snap(num(start, "offset") + travel, step);
            match f.as_object_mut() {
                Some(o) if v == 0.0 => {
                    o.remove("offset");
                }
                _ => f["offset"] = json!(v),
            }
        }
        Kind::OffsetFace => f["distance"] = json!(snap(num(start, "distance") + travel, step)),
        Kind::Draft if lever > 1e-3 => {
            let raw = draft_angle(draft_delta(num(start, "angle"), lever) + travel, lever);
            let by = if fine { DRAFT_STEP / 10.0 } else { DRAFT_STEP };
            f["angle"] = json!(snap(raw, by).clamp(-MAX_DRAFT, MAX_DRAFT));
        }
        _ => {}
    }
    f
}

/// What a normal arrow's frame is taken from: a split's plane and bodies, a face tool's first face alone, so an edit
/// of the value or of the other faces leaves the arrow where it was.
pub fn frame_key(kind: Kind, f: &Value) -> String {
    let get = |k: &str| f.get(k).unwrap_or(&Value::Null).to_string();
    match kind {
        Kind::Split => format!("{} {} {}", get("plane"), get("bodies"), get("body")),
        _ => first_face(f).map_or_else(String::new, Value::to_string),
    }
}

fn first_face(f: &Value) -> Option<&Value> {
    let faces = f.get("faces")?;
    faces.as_array().map_or(Some(faces), |a| a.first())
}

/// The bodies a split cuts, in the engine's order: `bodies`, then `body`, then the last body.
pub fn split_sources(f: &Value) -> Value {
    if let Some(a) = f.get("bodies").and_then(Value::as_array).filter(|a| !a.is_empty()) {
        return json!({"bodies": a});
    }
    match f.get("body").and_then(Value::as_str).filter(|b| !b.is_empty()) {
        Some(b) => json!({"bodies": [b]}),
        None => json!({}),
    }
}

/// Where a normal arrow stands, none for a draft whose face lies on its neutral plane.
pub fn arrow_at(kind: Kind, f: &Value, base: Vec3, normal: Vec3, lever: f32) -> Option<Vec3> {
    if kind == Kind::Draft && lever <= 1e-3 {
        return None;
    }
    Some(base + normal * along(kind, f, lever) as f32)
}

/// The one arrow along `normal`, coloured as the world axis it leans on most.
pub fn outline_along(at: Vec3, normal: Vec3, world_per_px: f32) -> Vec<(Handle, Vec<Vec3>)> {
    let a = normal.abs();
    let k = if a.x >= a.y && a.x >= a.z {
        0
    } else if a.y >= a.z {
        1
    } else {
        2
    };
    vec![(Handle::Arrow(k), vec![at, at + normal * feel::SHORT_ARROW * world_per_px])]
}

impl Viewport {
    /// The running tool's feature when it has handles, with its kind and where they sit.
    fn gizmo_target(&mut self) -> Option<(Kind, Value, Vec3)> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = tools::feature(self.doc()?, &tool.feature)?.clone();
        let kind = kind(&f)?;
        if kind.along_normal() {
            let key = format!("{} {}", tool.feature, frame_key(kind, &f));
            let axis = f.get("axis").and_then(Value::as_str).unwrap_or("Z").to_string();
            if self.gizmo.drag.is_none() {
                if key != self.gizmo.key {
                    (self.gizmo.pivot, self.gizmo.normal) = self.normal_frame(kind, &f)?;
                    self.gizmo.key = key;
                    self.gizmo.lever_axis = None;
                }
                if kind == Kind::Draft && self.gizmo.lever_axis.as_deref() != Some(&axis) {
                    self.gizmo.lever = self.draft_lever_of(&f, &axis).unwrap_or(0.0);
                    self.gizmo.lever_axis = Some(axis);
                }
            }
            let at = arrow_at(kind, &f, self.gizmo.pivot, self.gizmo.normal, self.gizmo.lever)?;
            return Some((kind, f, at));
        }
        let key = format!(
            "{} {} {}",
            tool.feature,
            f.get("bodies").unwrap_or(&Value::Null),
            f.get("features").unwrap_or(&Value::Null)
        );
        if key != self.gizmo.key && self.gizmo.drag.is_none() {
            let shown = self.shown_bodies();
            let (lo, hi) = tools::sources_extent(&f, &shown)?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            self.gizmo.pivot = pivot_of(kind, &f, centre);
            self.gizmo.key = key;
        }
        let at = anchor(kind, &f, self.gizmo.pivot);
        Some((kind, f, at))
    }

    /// Where a normal arrow starts at the value 0 and which way it points.
    fn normal_frame(&self, kind: Kind, f: &Value) -> Option<(Vec3, Vec3)> {
        if kind == Kind::Split {
            let (o, n) = split_plane(f)?;
            let (lo, hi) = tools::sources_extent(&split_sources(f), &self.shown_bodies())?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            return Some((centre - n * n.dot(centre - o), n));
        }
        let first = first_face(f)?;
        let point = vec3(first.get("point"))?;
        let Some(crate::selection::Pick::Face { normal, .. }) = super::resolve::resolve(&self.scene, &[], first) else {
            return None;
        };
        Some((point, Vec3::from(normal).try_normalize()?))
    }

    /// A draft face's height above the low side of its body along `axis`.
    fn draft_lever_of(&self, f: &Value, axis: &str) -> Option<f32> {
        let body = first_face(f)?.get("body")?.as_str()?;
        let (lo, _) = tools::sources_extent(&json!({"bodies": [body]}), &self.shown_bodies())?;
        Some(draft_lever(self.gizmo.pivot, Vec3::from(lo), axis))
    }

    /// Drops the cached pivot and takes it again from the bodies as they stand, before the tool's feature builds.
    pub(super) fn gizmo_reset(&mut self) {
        self.gizmo = Gizmo::default();
        self.gizmo_target();
    }

    fn world_per_px(&self, at: Vec3) -> Option<f32> {
        let right = self.camera.view().row(0).truncate().normalize();
        let (a, b) = (self.to_screen(at)?, self.to_screen(at + right)?);
        let d = ((b.x - a.x).as_f32().powi(2) + (b.y - a.y).as_f32().powi(2)).sqrt();
        (d > 1e-6).then(|| 1.0 / d)
    }

    fn gizmo_shapes(&self, kind: Kind, at: Vec3) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let wpp = self.world_per_px(at)?;
        let screen = |w: &Vec3| self.to_screen(*w).map(|p| Vec2::new(p.x.as_f32(), p.y.as_f32()));
        let lines = match kind.along_normal() {
            true => outline_along(at, self.gizmo.normal, wpp),
            false => outline(kind, at, wpp),
        };
        lines.iter().map(|(h, line)| line.iter().map(screen).collect::<Option<Vec<_>>>().map(|l| (*h, l))).collect()
    }

    /// A reading of the cursor for `handle`: a length along an arrow, degrees about a ring or a circular axis.
    fn gizmo_reading(&self, kind: Kind, handle: Handle, at: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (o, d) = self.ray_at(position);
        let (axis, angular) = match handle {
            _ if kind.along_normal() => (self.gizmo.normal, false),
            Handle::Arrow(k) => (AXES[k], kind == Kind::Circular),
            Handle::Ring(k) => (AXES[k], true),
        };
        if !angular {
            return super::drag::axis_travel(at, axis, o, d).map(f64::from);
        }
        let facing = d.dot(axis);
        // Edge on, a pixel of mouse would be an unbounded turn.
        if facing.abs() < 0.12 {
            return None;
        }
        let p = o + d * ((at - o).dot(axis) / facing);
        Some(angle_at(p, at, axis))
    }

    pub(super) fn gizmo_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((kind, mut f, at)) = self.gizmo_target() else { return false };
        let Some(shapes) = self.gizmo_shapes(kind, at) else { return false };
        let Some(handle) = hit(&shapes, Vec2::new(position.x.as_f32(), position.y.as_f32())) else { return false };
        let turned = match (kind, handle) {
            (Kind::Circular, Handle::Arrow(k)) => Some(grabbed_axis(&f, k)),
            (Kind::Linear, Handle::Arrow(k)) => {
                Some(linear_axis(&f, k, crate::tools::sources_extent(&f, &self.shown_bodies())))
            }
            _ => None,
        };
        if let Some(turned) = turned {
            if turned != f {
                self.gizmo_apply(&turned, cx);
                f = turned;
            }
        }
        let at = anchor(kind, &f, self.gizmo.pivot);
        let last = self.gizmo_reading(kind, handle, at, position).unwrap_or(0.0);
        self.gizmo.drag = Some(Drag { handle, start: f, at, last, travel: 0.0 });
        cx.notify();
        true
    }

    pub(super) fn gizmo_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &self.gizmo.drag else {
            if e.pressed_button.is_none() {
                let hover = self
                    .gizmo_target()
                    .and_then(|(kind, _, at)| self.gizmo_shapes(kind, at))
                    .and_then(|s| hit(&s, Vec2::new(e.position.x.as_f32(), e.position.y.as_f32())));
                if hover != self.gizmo.hover {
                    self.gizmo.hover = hover;
                    cx.notify();
                }
            }
            return false;
        };
        let Some(kind) = kind(&drag.start) else { return false };
        let (handle, at) = (drag.handle, drag.at);
        let Some(reading) = self.gizmo_reading(kind, handle, at, e.position) else { return true };
        let step = feel::step(kind, self.world_per_px(at).unwrap_or(0.1), e.modifiers.shift);
        let Some(drag) = &mut self.gizmo.drag else { return true };
        let angular = matches!(handle, Handle::Ring(_)) || kind == Kind::Circular;
        drag.travel = if angular { drag.travel + wrap(reading - drag.last) } else { drag.travel + reading - drag.last };
        drag.last = reading;
        let next = match kind.along_normal() {
            true => pushed(kind, &drag.start, self.gizmo.lever, drag.travel, step, e.modifiers.shift),
            false => dragged(kind, &drag.start, self.gizmo.pivot, handle, drag.travel, step, e.modifiers.shift),
        };
        self.gizmo_apply(&next, cx);
        true
    }

    fn gizmo_apply(&mut self, f: &Value, cx: &mut Context<Self>) {
        let Some(id) = f.get("id").and_then(Value::as_str).map(str::to_string) else { return };
        if self.doc().and_then(|d| tools::feature(d, &id)) == Some(f) {
            return;
        }
        let f = f.clone();
        if let Err(e) = self.edit(move |d| tools::replace(d, &id, f.clone()), cx) {
            self.message = Some(e);
        }
    }

    pub(super) fn gizmo_release(&mut self, cx: &mut Context<Self>) {
        if self.gizmo.drag.take().is_some() {
            cx.notify();
        }
    }

    /// `idle` and `hot` colour the one arrow along a normal, FundaCAD 1's accent handle; the move and pattern
    /// handles keep their own colours.
    pub(super) fn paint_gizmo(&mut self, idle: Hsla, hot: Hsla, window: &mut Window) {
        let Some((kind, _, at)) = self.gizmo_target() else { return };
        let Some(shapes) = self.gizmo_shapes(kind, at) else { return };
        let grabbed = self.gizmo.drag.as_ref().map(|d| d.handle);
        let lit = grabbed.or(self.gizmo.hover);
        let pt = |v: Vec2| point(px(v.x), px(v.y));
        let look = feel::arrow(kind);
        let along = kind.along_normal();
        for (h, line) in &shapes {
            let (width, color) = match *h {
                Handle::Arrow(k) => {
                    let color = match (lit == Some(*h), along) {
                        (true, true) => hot,
                        (true, false) => feel::hot(),
                        (false, true) => idle,
                        (false, false) => feel::axis(k),
                    };
                    (look.shaft, color)
                }
                Handle::Ring(k) => {
                    let r = feel::ring_look(*h, self.gizmo.hover, grabbed);
                    let color = if r.held { feel::hot() } else { feel::axis(k) };
                    (r.width, color.opacity(r.opacity))
                }
            };
            let mut line = line.clone();
            let head = match (*h, line.as_slice()) {
                (Handle::Arrow(_), &[root, tip]) => {
                    let dir = (tip - root).try_normalize().unwrap_or(Vec2::X);
                    // Seen end on, an arrow can be shorter on screen than its head.
                    let base = tip - dir * look.head.min(tip.distance(root));
                    line[1] = base;
                    Some((tip, base, Vec2::new(-dir.y, dir.x) * look.head_r))
                }
                _ => None,
            };
            let mut b = PathBuilder::stroke(px(width));
            for (i, v) in line.iter().enumerate() {
                if i == 0 {
                    b.move_to(pt(*v))
                } else {
                    b.line_to(pt(*v))
                }
            }
            if let Ok(p) = b.build() {
                window.paint_path(p, color);
            }
            if let Some((tip, base, side)) = head {
                let mut b = PathBuilder::fill();
                b.move_to(pt(tip));
                b.line_to(pt(base + side));
                b.line_to(pt(base - side));
                b.close();
                if let Ok(p) = b.build() {
                    window.paint_path(p, color);
                }
            }
        }
    }
}
