//! Drag handles over the view for a running Move or pattern: arrows slide a move or set a pattern's spacing, Move's
//! rings turn it, its squares slide it in a plane, its cubes resize and its origin dot moves the pivot, a circular
//! pattern's arrows choose the axis and sweep its angle. Split, Draft and Offset Face get one push handle along their
//! plane or face normal for the offset, the angle and the distance.

#[cfg(test)]
#[path = "gizmo_datum_tests.rs"]
mod datum_tests;
#[cfg(test)]
#[path = "gizmo_preview_tests.rs"]
mod preview_tests;
#[cfg(test)]
#[path = "gizmo_tests.rs"]
mod tests;

#[path = "gizmo_datum.rs"]
pub mod datum;
#[path = "gizmo_edge_on.rs"]
mod edge_on;
#[path = "gizmo_feel.rs"]
pub mod feel;
#[path = "gizmo_follow.rs"]
pub mod follow;
#[path = "gizmo_free.rs"]
pub mod free;
#[path = "gizmo_grip.rs"]
mod grip;
pub(super) use grip::{drag_handle, HandleKind};
#[path = "gizmo_outline.rs"]
mod outline;
#[path = "gizmo_paint.rs"]
mod paint;
pub(super) use paint::{shape, taper_arc as paint_taper_arc};
#[path = "gizmo_freeform.rs"]
pub mod freeform;
#[path = "gizmo_parts.rs"]
pub mod parts;
#[path = "gizmo_sketch.rs"]
pub mod sketch;
#[path = "gizmo_typed.rs"]
pub mod typed;

use glam::{DQuat, DVec3, EulerRot, Vec2, Vec3};
use gpui::{Context, Modifiers, MouseMoveEvent, Pixels, Point};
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
    /// faceOffsetTool.ts's shell mode: the arrow points into the body off the first opening and stays there, the thickness it
    /// drags never goes under 0.
    Shell,
    /// A datum plane's offset along the normal of the plane it is taken from, datumPoseTool.ts's arrow.
    Datum,
    /// extrudeTool.ts's depth arrow off the picked areas along the sketch normal, with its taper handle beside it.
    Extrude,
    /// A rib or web's thickness, off the middle of its line.
    Rib,
    /// A pipe's outer diameter, off the middle of its path.
    Pipe,
}

impl Kind {
    pub fn along_normal(self) -> bool {
        matches!(
            self,
            Kind::Split
                | Kind::Draft
                | Kind::OffsetFace
                | Kind::Shell
                | Kind::Datum
                | Kind::Extrude
                | Kind::Rib
                | Kind::Pipe
        )
    }
}

/// FundaCAD 1's draftTool limit, past it the faces fold over.
const MAX_DRAFT: f64 = 60.0;
/// Degrees a draft drag snaps to, Shift makes it a tenth.
const DRAFT_STEP: f64 = 1.0;
/// extrudeTool.ts MAX_TAPER_DEG.
const MAX_TAPER: f64 = 88.0;
/// How far past the far face the taper arc's centre floats, in pixels: extrudeTool.ts TAPER_ABOVE_PX, so its crest
/// at manipulator.ts ARC_RADIUS more stands clear of the depth arrow's head.
pub const TAPER_PX: f32 = 48.0;
/// extrudeTool.ts: under this taper the walls are straight and no guide is drawn.
const TAPER_EPS: f64 = 0.05;
/// extrudeTool.ts TAPER_MIN_DEPTH: under it atan(inset / depth) has too short a lever and no handle is offered.
const TAPER_MIN_DEPTH: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    Arrow(usize),
    Ring(usize),
    /// The square in the plane square to this axis.
    Plane(usize),
    Cube(usize),
    Origin,
    /// The one handle along a normal, coloured by the world axis it leans on most.
    Push(usize),
    /// An extrude's taper, dragged against the sketch's +X to lean the walls in.
    Taper,
    /// Move's centre dragged without Shift, carrying the bodies in the view plane. Never hit, a press on the centre
    /// turns into it.
    Free,
}

impl Handle {
    /// moveTool.ts hitHandle's order where two overlap: the origin, then arrows, squares, cubes, rings.
    fn rank(self) -> u8 {
        match self {
            // extrudeTool.ts tests the taper first, it floats beside the depth arrow.
            Handle::Origin | Handle::Taper | Handle::Free => 0,
            Handle::Arrow(_) | Handle::Push(_) => 1,
            Handle::Plane(_) => 2,
            Handle::Cube(_) => 3,
            Handle::Ring(_) => 4,
        }
    }
}

#[derive(Default)]
pub struct Gizmo {
    key: String,
    /// The tool feature and document change count `key` was last checked at, so a paint skips formatting it.
    keyed: Option<(String, u64)>,
    pivot: Vec3,
    hover: Option<Handle>,
    /// The handle last dragged, lit until another is, as FundaCAD 1 keeps it for the next typed value.
    last: Option<Handle>,
    /// Whether the origin was last let go on a point the model has.
    snapped: bool,
    drag: Option<Drag>,
    /// For the kinds along a normal: the normal, and a draft's height above its neutral plane.
    normal: Vec3,
    lever: f32,
    /// The draft axis `lever` was taken for.
    lever_axis: Option<String>,
    /// The axis an extrude's taper handle is dragged along, the sketch's +X as extrudeTool.ts's taperAxis.
    side: Vec3,
    /// The extrude's depth no longer follows the cursor: a value was typed or the taper was taken.
    held: bool,
    follow_from: Option<f32>,
    /// How far the extrude's profile reaches along `side` from the pivot, where the taper guide stands.
    reach: f32,
    /// A datum plane's Tilt X, Tilt Y and Spin axes as it stands.
    turns: [Vec3; 3],
    /// The document as a body move's last Enter or drag left it.
    entered: Option<crate::tools::Doc>,
    /// Counts each time `entered` is taken, so the shell shows MOVE and ANGLE again from 0.
    based: u64,
    /// The way the last free drag ran, what a typed MOVE runs along after it.
    free_dir: Option<DVec3>,
    /// Each Press/Pull face selector's edge rings, read off the mesh before the preview moved it.
    push_rings: Vec<(Value, Option<Vec<super::sweep_outline::Ring>>)>,
    /// The swept outline this frame's depth tested pass drew, for the through pass.
    outline: Option<outline::Drawn>,
}

impl Gizmo {
    /// Where the arrow of `kind` stands and its way, None until it was placed for `f` as it is.
    pub(super) fn root(&self, kind: Kind, feature: &str, f: &Value) -> Option<(Vec3, Vec3)> {
        (self.key == arrow_key(kind, feature, f)).then_some((self.pivot, self.normal))
    }

    #[cfg(test)]
    pub(super) fn shift_root(&mut self, by: Vec3) {
        self.pivot += by;
    }
}

fn arrow_key(kind: Kind, feature: &str, f: &Value) -> String {
    format!("{feature} {}", frame_key(kind, f))
}

struct Drag {
    handle: Handle,
    start: Value,
    at: Vec3,
    last: f64,
    travel: f64,
    /// The reading at the press: a ring's start angle, a cube's distance out along its axis.
    first: f64,
    /// Where a square's plane was met at the press.
    point: Vec3,
    /// The ring's turn so far as it snapped, what the dial shows.
    turned: f64,
    /// The line a ring turns about.
    axis: Vec3,
    /// The step the drag snaps to, as the prompt words it.
    step: Option<String>,
    resize: Option<Resize>,
    /// A body move's document at the press, so a release knows whether the drag left anything changed.
    pressed: Option<crate::tools::Doc>,
    /// A ring grabbed nearly edge on, read along its screen tangent.
    edge_on: Option<edge_on::EdgeOn>,
    /// Where the press was, and whether the pointer has since left it by more than `DRAG_SLOP_PX`.
    down: Vec2,
    moved: bool,
    /// The cursor now, which a body move's value chip follows.
    cursor: Vec2,
    /// What a free drag may land the pivot on, and whether it is on one now.
    points: Vec<(Vec3, parts::PointKind)>,
    snapped: bool,
    /// The pivot at the press, which Esc puts back after an origin drag.
    pivot: Vec3,
    /// The armed handle, the free drag's way and the origin's snap as the press found them, which Esc puts back.
    kept: (Option<Handle>, Option<DVec3>, bool),
}

/// extrudeTool.ts's 3 px, under which a press on the taper is a click and not a drag.
const DRAG_SLOP_PX: f32 = 3.0;

/// Whether letting go of the taper finishes the extrude: once it moved or swung the walls, and only with depth to
/// swing them about.
fn taper_commits(moved: bool, start: &Value, now: Option<&Value>) -> bool {
    let depth = now.map_or(num(start, "distance"), |f| num(f, "distance")).abs();
    let swung = now.is_some_and(|f| num(f, "taper") != num(start, "taper"));
    depth > 1e-3 && (moved || swung)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Release {
    Finish,
    Hold,
    Stay,
}

/// As extrudeTool.ts onUp, a press on the depth arrow that never travelled accepts the depth, a travelled one holds
/// it where it was let go (depthHeld), and the taper finishes once it moved.
fn released(handle: Handle, moved: bool, start: &Value, now: Option<&Value>) -> Release {
    match handle {
        _ if !follow::follows(start) => Release::Stay,
        Handle::Taper if kind(start) == Some(Kind::Extrude) && taper_commits(moved, start, now) => Release::Finish,
        Handle::Taper => Release::Stay,
        _ if moved => Release::Hold,
        _ => Release::Finish,
    }
}

/// A cube drag's scale feature: its id, factors and centre at the press, and the bodies' extent before any resize.
struct Resize {
    id: String,
    from: [f64; 3],
    about: Vec3,
    extent: [f64; 3],
}

/// None too when a value the handles drag is bound to a parameter, a drag would write a number over the name.
pub fn kind(f: &Value) -> Option<Kind> {
    let (kind, keys): (Kind, &[&str]) = match f.get("type")?.as_str()? {
        "move" | "duplicate" => (Kind::Move, &["dx", "dy", "dz", "rx", "ry", "rz"]),
        "patternLinear" => (Kind::Linear, &["spacing"]),
        "patternRect" => (Kind::Rect, &["spacingX", "spacingY"]),
        "patternCircular" => (Kind::Circular, &["angle"]),
        // A split on a datum plane goes where the datum goes, the inspector shows it no offset either.
        "split" if f.get("planeId").and_then(Value::as_str).is_none_or(str::is_empty) => {
            if f.as_object().is_some_and(crate::tools::cutters::only) {
                return None;
            }
            (Kind::Split, &["offset"])
        }
        "draft" => (Kind::Draft, &["angle"]),
        // pressPullTool.ts pushes its one face along the normal as an offset face does, with the same arrow.
        "offsetFace" | "press-pull" => (Kind::OffsetFace, &["distance"]),
        // faceOffsetTool.ts's thicken mode, the same arrow on the thickness.
        "thicken" => (Kind::OffsetFace, &["thickness"]),
        "emboss" => (Kind::OffsetFace, &["depth"]),
        "shell" => (Kind::Shell, &["thickness"]),
        "rib" if f.get("sketch").is_some_and(Value::is_string) => (Kind::Rib, &["thickness"]),
        "pipe" if !tools::along::unset(f) => (Kind::Pipe, &["diameter"]),
        "extrude" if f.get("thin") != Some(&Value::Bool(true)) && f.get("sketch").is_some_and(Value::is_string) => {
            (Kind::Extrude, &["distance", "taper"])
        }
        // Only the forms that lay the plane off a reference plane, a datum through edges or points has no offset.
        "datumPlane" if f.get("through").is_none() && crate::sketch::Plane::from_spec(f.get("plane")?).is_some() => {
            (Kind::Datum, &["offset"])
        }
        _ => return None,
    };
    let bound = keys.iter().any(|k| f.get(*k).is_some_and(|v| !v.is_null() && !v.is_number()));
    (!bound).then_some(kind)
}

/// A round face's Press/Pull has the radial arrow instead of the normal one.
pub fn arrow_kind(f: &Value, round: bool) -> Option<Kind> {
    kind(f).filter(|k| !round || *k != Kind::OffsetFace)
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
        out.extend((0..3).map(Handle::Plane));
        out.extend((0..3).map(Handle::Cube));
        out.push(Handle::Origin);
    }
    out
}

/// The value the face arrow pushes: a thicken's thickness, else the distance.
pub fn push_key(f: &Value) -> &'static str {
    match f.get("type").and_then(Value::as_str) {
        Some("thicken") => "thickness",
        Some("emboss") => "depth",
        _ => "distance",
    }
}

fn num(f: &Value, key: &str) -> f64 {
    f.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn still_move(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("move")
        && ["dx", "dy", "dz", "rx", "ry", "rz"].iter().all(|k| num(f, k).abs() <= 1e-9)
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

pub(super) fn snap(v: f64, step: f64) -> f64 {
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
                Handle::Plane(n) => parts::plane_quad(at, n, world_per_px),
                Handle::Cube(k) => parts::cube_corners(at, k, world_per_px),
                Handle::Origin | Handle::Push(_) | Handle::Taper | Handle::Free => vec![at],
            };
            (h, line)
        })
        .collect()
}

pub(super) fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// The handle under `p` within its grab distance, by moveTool.ts's order where two overlap and then the nearest.
/// A square or a cube is a closed outline taken from inside, the origin a lone point.
/// The push handle is at `push` of its full size, its grab shrinking with it as manipulator.ts's does.
pub fn hit(shapes: &[(Handle, Vec<Vec2>)], p: Vec2, push: f32) -> Option<Handle> {
    let mut best: Option<(u8, f32, Handle)> = None;
    for (h, line) in shapes {
        let d = match (h, line.as_slice()) {
            (Handle::Push(_), &[root, tip]) => parts::push_reach(root, tip, p, push) + feel::grab(*h),
            (Handle::Plane(_) | Handle::Cube(_), l) if parts::inside(l, p) => 0.0,
            (_, [one]) => p.distance(*one),
            (_, l) => l.windows(2).map(|w| to_segment(p, w[0], w[1])).fold(f32::INFINITY, f32::min),
        };
        let d = if matches!(h, Handle::Arrow(_)) { d - 1.5 } else { d };
        if d <= feel::grab(*h) && best.is_none_or(|(r, b, _)| (h.rank(), d) < (r, b)) {
            best = Some((h.rank(), d, *h));
        }
    }
    best.map(|(_, _, h)| h)
}

/// The feature after a drag of `travel` (a length along an arrow, degrees about a ring or a circular axis) from `start`.
pub fn dragged(kind: Kind, start: &Value, pivot: Vec3, handle: Handle, travel: f64, step: f64, fine: bool) -> Value {
    let mut f = start.clone();
    let turn = if fine { 1.0 } else { TURN_STEP };
    match (kind, handle) {
        (Kind::Move, Handle::Arrow(k)) => {
            // Only the dragged d moves, as parts::slid: a recompose would round the other two and the turn, and could
            // swap the Euler angles for an equal turn.
            let (_, t) = decompose(start, pivot.as_dvec3());
            let key = ["dx", "dy", "dz"][k];
            f[key] = json!(clean(num(start, key) + snap(t[k] + travel, step) - t[k]));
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

/// Engraving keeps a positive depth in the document while its arrow runs inward.
fn engraved(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("emboss") && f.get("operation").and_then(Value::as_str) == Some("cut")
}

/// How far along the normal the arrow stands for the feature's value.
pub fn along(kind: Kind, f: &Value, lever: f32) -> f64 {
    match kind {
        Kind::Split | Kind::Datum => num(f, "offset"),
        Kind::OffsetFace if engraved(f) => -num(f, "depth"),
        Kind::OffsetFace | Kind::Extrude => num(f, push_key(f)),
        Kind::Draft => draft_delta(num(f, "angle"), lever),
        Kind::Rib => num(f, "thickness") * rib_share(f),
        Kind::Pipe => num(f, "diameter") / 2.0,
        _ => 0.0,
    }
}

/// How much of a rib's thickness lies on the arrow's side of the line.
fn rib_share(f: &Value) -> f64 {
    if tools::rib::centred(f) {
        0.5
    } else {
        1.0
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
        Kind::OffsetFace if push_key(start) == "depth" => {
            let change = if engraved(start) { -travel } else { travel };
            f["depth"] = json!(snap(num(start, "depth") + change, step).max(step));
        }
        Kind::OffsetFace => {
            let key = push_key(start);
            f[key] = json!(snap(num(start, key) + travel, step));
        }
        Kind::Shell => f["thickness"] = json!(snap(num(start, "thickness") + travel, step).max(0.0) + 0.0),
        Kind::Rib => {
            let v = snap(num(start, "thickness") + travel / rib_share(start), step);
            f["thickness"] = json!(v.max(step));
        }
        Kind::Pipe => f["diameter"] = json!(snap(num(start, "diameter") + 2.0 * travel, step).max(step)),
        // extrudeTool.ts drags the depth free, kept to a thousandth as buildFeature writes it.
        Kind::Extrude => f["distance"] = json!(((num(start, "distance") + travel) * 1000.0).round() / 1000.0 + 0.0),
        Kind::Datum => f["offset"] = json!(snap(num(start, "offset") + travel, step)),
        Kind::Draft if lever > 1e-3 => {
            let raw = draft_angle(draft_delta(num(start, "angle"), lever) + travel, lever);
            let by = if fine { DRAFT_STEP / 10.0 } else { DRAFT_STEP };
            f["angle"] = json!(snap(raw, by).clamp(-MAX_DRAFT, MAX_DRAFT));
        }
        _ => {}
    }
    f
}

/// extrudeTool.ts's taper drag: `travel` against the sketch's +X leans the walls in by atan(inset / depth), for a cut
/// as for a join, since the depth's sign moves the handle and not the axis.
pub fn tapered(start: &Value, travel: f64, fine: bool) -> Value {
    let mut f = start.clone();
    let depth = num(start, "distance").abs();
    if depth <= 1e-3 {
        return f;
    }
    let inset = num(start, "taper").to_radians().tan() * depth - travel;
    let raw = inset.atan2(depth).to_degrees();
    f["taper"] = json!(snap(raw, if fine { DRAFT_STEP / 10.0 } else { DRAFT_STEP }).clamp(-MAX_TAPER, MAX_TAPER));
    f
}

/// An extrude's arrow root at depth 0, the mean of its region points on the sketch plane, or of the whole sketch's
/// areas when it names none, and the sketch normal.
pub fn extrude_frame(doc: &tools::Doc, f: &Value) -> Option<(Vec3, Vec3)> {
    let e = crate::sketch::Editor::open(doc, f.get("sketch")?.as_str()?)?;
    let picked: Vec<DVec3> = f
        .get("regions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| vec3(Some(p)).map(|v| v.as_dvec3()))
        .collect();
    let pts = if picked.is_empty() { e.fill_points().into_iter().map(DVec3::from).collect() } else { picked };
    if pts.is_empty() {
        return None;
    }
    let mean = pts.iter().sum::<DVec3>() / pts.len() as f64;
    Some((e.plane.to_3d(e.plane.to_2d(mean)).as_vec3(), e.plane.n.as_vec3().try_normalize()?))
}

/// The sketch's own +X in the world, extrudeTool.ts's taperAxis.
pub fn extrude_side(doc: &tools::Doc, f: &Value) -> Option<Vec3> {
    let e = crate::sketch::Editor::open(doc, f.get("sketch")?.as_str()?)?;
    e.plane.u.as_vec3().try_normalize()
}

/// Where the taper arc's centre floats: past the far face along the way the arrow points, none without depth to
/// swing.
pub fn taper_at(f: &Value, tip: Vec3, out: Vec3, world_per_px: f32) -> Option<Vec3> {
    (num(f, "distance").abs() >= TAPER_MIN_DEPTH).then(|| tip + out * TAPER_PX * world_per_px)
}

/// manipulator.ts createRotationArc about `centre`: swung in the plane of `side` and `out`, its sweep centred on
/// `out` so the crest stands farthest from the face.
pub fn taper_arc(centre: Vec3, side: Vec3, out: Vec3, world_per_px: f32) -> Vec<Vec3> {
    let r = feel::TAPER_ARC_R * world_per_px;
    let start = std::f32::consts::FRAC_PI_2 - feel::TAPER_SWEEP / 2.0;
    (0..=feel::TAPER_ARC_STEPS)
        .map(|i| {
            let a = start + feel::TAPER_SWEEP * i as f32 / feel::TAPER_ARC_STEPS as f32;
            centre + (side * a.cos() + out * a.sin()) * r
        })
        .collect()
}

/// extrudeTool.ts updateTaperGuide: from the straight wall up `out` to the leaning one and back, on the profile's far
/// side along `side`, with the swept arc between. None while the walls stand straight.
pub fn taper_guide(f: &Value, pivot: Vec3, side: Vec3, out: Vec3, reach: f32) -> Option<Vec<Vec3>> {
    let taper = num(f, "taper");
    if taper.abs() < TAPER_EPS {
        return None;
    }
    let depth = num(f, "distance").abs() as f32;
    let (base, r, rad) = (pivot + side * reach, depth * 0.6, taper.to_radians() as f32);
    // Positive leans the far face in, toward the centre, so the wall tips away from `side`.
    let lean = |a: f32| base + (out * a.cos() - side * a.sin()) * r;
    let steps = 24;
    let mut pts = vec![base, lean(0.0)];
    pts.extend((0..=steps).map(|i| lean(rad * i as f32 / steps as f32)));
    pts.extend([lean(rad), base]);
    Some(pts)
}

/// The farthest the extrude's picked areas reach along the sketch's +X from `centre`, each area the smallest outline
/// around its point.
pub fn extrude_reach(doc: &tools::Doc, f: &Value, centre: Vec3) -> Option<f32> {
    let e = crate::sketch::Editor::open(doc, f.get("sketch")?.as_str()?)?;
    let outlines = e.regions();
    let picked: Vec<glam::DVec2> = f
        .get("regions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| vec3(Some(p)).map(|v| e.plane.to_2d(v.as_dvec3())))
        .collect();
    let picked = if picked.is_empty() { crate::sketch::regions::fill_points(&outlines) } else { picked };
    let area = |o: &Vec<glam::DVec2>| {
        let (lo, hi) = o.iter().fold((glam::DVec2::MAX, glam::DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        (hi - lo).x * (hi - lo).y
    };
    let side = e.plane.u.as_vec3().try_normalize()?;
    picked
        .iter()
        .filter_map(|p| {
            let o = outlines
                .iter()
                .filter(|o| crate::sketch::regions::contains(o, *p))
                .min_by(|a, b| area(a).total_cmp(&area(b)))?;
            o.iter().map(|q| (e.plane.to_3d(*q).as_vec3() - centre).dot(side)).reduce(f32::max)
        })
        .reduce(f32::max)
}

/// What a normal arrow's frame is taken from: a split's plane and bodies, a face tool's first face alone, so an edit
/// of the value or of the other faces leaves the arrow where it was.
pub fn frame_key(kind: Kind, f: &Value) -> String {
    let get = |k: &str| f.get(k).unwrap_or(&Value::Null).to_string();
    match kind {
        Kind::Split => format!("{} {} {}", get("plane"), get("bodies"), get("body")),
        Kind::Datum => format!("{} {} {}", get("plane"), get("shiftX"), get("shiftY")),
        Kind::Extrude => format!("{} {}", get("sketch"), get("regions")),
        Kind::Pipe => format!("{} {}", get("path"), get("edges")),
        Kind::Rib => format!("{} {} {} {}", get("sketch"), get("curves"), get("kind"), get("side")),
        _ => first_face(f).map_or_else(String::new, Value::to_string),
    }
}

fn first_face(f: &Value) -> Option<&Value> {
    let faces = f.get("faces").or_else(|| f.get("face"))?;
    faces.as_array().map_or(Some(faces), |a| a.first())
}

/// A datum plane's reference plane moved by its shifts, the arrow's root, and the reference normal.
pub fn datum_frame(f: &Value) -> Option<(Vec3, Vec3)> {
    let p = crate::sketch::Plane::from_spec(f.get("plane")?)?;
    Some((datum::base(f)?.as_vec3(), p.n.as_vec3().try_normalize()?))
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

/// Which way a face tool's arrow points off a face whose outward normal is `normal`: a shell's into the body.
pub fn face_arrow(kind: Kind, normal: Vec3) -> Vec3 {
    if kind == Kind::Shell {
        -normal
    } else {
        normal
    }
}

/// Where a normal arrow stands, none for a draft whose face lies on its neutral plane.
pub fn arrow_at(kind: Kind, f: &Value, base: Vec3, normal: Vec3, lever: f32) -> Option<Vec3> {
    if kind == Kind::Draft && lever <= 1e-3 {
        return None;
    }
    Some(base + normal * along(kind, f, lever) as f32)
}

/// The one push handle along `normal`, `scale` of its full size, named for the world axis it leans on most.
pub fn outline_along(at: Vec3, normal: Vec3, world_per_px: f32, scale: f32) -> Vec<(Handle, Vec<Vec3>)> {
    let a = normal.abs();
    let k = if a.x >= a.y && a.x >= a.z {
        0
    } else if a.y >= a.z {
        1
    } else {
        2
    };
    vec![(Handle::Push(k), vec![at, at + normal * feel::SHORT_ARROW * world_per_px * scale])]
}

/// manipulator.ts handleScale: full size until the handle would cover GLYPH_MODEL_FRACTION of the model on screen,
/// then smaller, never under MIN_PUSH_SCALE.
pub fn push_scale(model_diagonal: Option<f32>, world_per_px: f32) -> f32 {
    super::ground::glyph_scale(feel::SHORT_ARROW, model_diagonal, world_per_px, feel::MIN_PUSH_SCALE)
}

/// The field a handle of a step opened again writes alone, None for the kinds only a new step opens.
fn handle_field(kind: Kind, handle: Handle) -> Option<&'static str> {
    match (kind, handle) {
        (Kind::Datum, Handle::Push(_)) => Some("offset"),
        (Kind::Datum, Handle::Ring(k)) => Some(datum::TURNS[k]),
        (Kind::Extrude, Handle::Taper) => Some("taper"),
        (Kind::Pipe, Handle::Push(_)) => Some("diameter"),
        _ => None,
    }
}

impl Viewport {
    /// The running tool's feature when it has handles, with its kind and where they sit.
    pub(super) fn gizmo_target(&mut self) -> Option<(Kind, Value, Vec3)> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = self.live_feature(&tool.feature)?;
        let kind = arrow_kind(&f, self.round_push())?;
        if kind.along_normal() {
            let key = arrow_key(kind, &tool.feature, &f);
            let axis = f.get("axis").and_then(Value::as_str).unwrap_or("Z").to_string();
            if self.gizmo.drag.is_none() {
                if key != self.gizmo.key {
                    (self.gizmo.pivot, self.gizmo.normal) = self.normal_frame(kind, &f)?;
                    let side = (kind == Kind::Extrude).then(|| self.doc().and_then(|d| extrude_side(d, &f))).flatten();
                    self.gizmo.side = side.unwrap_or_else(|| self.gizmo.normal.any_orthonormal_vector());
                    let pivot = self.gizmo.pivot;
                    let reach = (kind == Kind::Extrude).then(|| self.doc().and_then(|d| extrude_reach(d, &f, pivot)));
                    self.gizmo.reach = reach.flatten().unwrap_or(0.0);
                    self.gizmo.key = key;
                    self.gizmo.keyed = None;
                    self.gizmo.lever_axis = None;
                    self.gizmo.follow_from = None;
                    self.gizmo.push_rings.clear();
                    self.push_rings_take(&f);
                }
                if kind == Kind::Datum {
                    self.gizmo.turns = datum::turn_axes(&f).unwrap_or([Vec3::X, Vec3::Y, Vec3::Z]);
                }
                if kind == Kind::Draft && self.gizmo.lever_axis.as_deref() != Some(&axis) {
                    self.gizmo.lever = self.draft_lever_of(&f, &axis).unwrap_or(0.0);
                    self.gizmo.lever_axis = Some(axis);
                }
            }
            let at = arrow_at(kind, &f, self.gizmo.pivot, self.gizmo.normal, self.gizmo.lever)?;
            return Some((kind, f, at));
        }
        let now = (tool.feature.clone(), self.changes());
        if self.gizmo.drag.is_none() && self.gizmo.keyed.as_ref() != Some(&now) {
            let key = format!(
                "{} {} {}",
                tool.feature,
                f.get("bodies").unwrap_or(&Value::Null),
                f.get("features").unwrap_or(&Value::Null)
            );
            if key != self.gizmo.key {
                let centre = match &tool.moved {
                    Some(m) => m.centre,
                    None => {
                        let (lo, hi) = tools::sources_extent(&f, &self.shown_bodies())?;
                        (Vec3::from(lo) + Vec3::from(hi)) * 0.5
                    }
                };
                self.gizmo.pivot = pivot_of(kind, &f, centre);
                self.gizmo.key = key;
            }
            self.gizmo.keyed = Some(now);
        }
        let at = anchor(kind, &f, self.gizmo.pivot);
        Some((kind, f, at))
    }

    /// Where a normal arrow starts at the value 0 and which way it points.
    pub(super) fn normal_frame(&self, kind: Kind, f: &Value) -> Option<(Vec3, Vec3)> {
        if kind == Kind::Datum {
            return datum_frame(f);
        }
        if kind == Kind::Extrude {
            return extrude_frame(self.doc()?, f);
        }
        if kind == Kind::Rib {
            return tools::rib::frame(self.doc()?, f);
        }
        if kind == Kind::Pipe {
            return match f.get("path").and_then(Value::as_str) {
                Some(path) => tools::pipe::sketch_frame(self.doc()?, path).or_else(|| {
                    let line = self.curve_line(path)?.into_iter().map(|p| p.as_vec3()).collect::<Vec<_>>();
                    tools::pipe::edge_frame(&line)
                }),
                None => tools::pipe::edge_frame(&self.picked_line(f.get("edges")?.as_array()?.first()?)?),
            };
        }
        if kind == Kind::Split {
            let (o, n) = split_plane(f)?;
            let (lo, hi) = tools::sources_extent(&split_sources(f), &self.shown_bodies())?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            return Some((centre - n * n.dot(centre - o), n));
        }
        let first = first_face(f)?;
        let point = vec3(first.get("point"))?;
        // The preview may have moved or opened the face already.
        let normal = match self.before_model.as_deref().and_then(|m| super::push_faces::normal_before(m, first)) {
            Some(n) => n,
            None => match super::resolve::resolve(&self.scene, &[], first)? {
                crate::selection::Pick::Face { normal, .. } => Vec3::from(normal),
                _ => return None,
            },
        };
        Some((point, face_arrow(kind, normal.try_normalize()?)))
    }

    /// The points of the edge `selector` means, before the running tool changed its body.
    fn picked_line(&self, selector: &Value) -> Option<Vec<Vec3>> {
        const ON_IT: f32 = 0.05;
        let (body, at) = (selector.get("body")?.as_str()?, vec3(selector.get("point"))?);
        let lines = match self.before_model.as_deref() {
            Some(m) => super::edges::polylines(m.iter().find(|b| b.id == body)?),
            None => self.scene.bodies.get(self.scene.body_index(body)?)?.lines.to_vec(),
        };
        let near = lines.into_iter().map(|l| (super::resolve::line_distance(&l, at), l));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d < ON_IT).map(|(_, l)| l)
    }

    /// A draft face's height above the low side of its body along `axis`.
    fn draft_lever_of(&self, f: &Value, axis: &str) -> Option<f32> {
        let body = first_face(f)?.get("body")?.as_str()?;
        let (lo, _) = tools::sources_extent(&json!({"bodies": [body]}), &self.shown_bodies())?;
        Some(draft_lever(self.gizmo.pivot, Vec3::from(lo), axis))
    }

    /// The running `feature`'s push arrow root and normal, as taken before its preview built.
    pub(super) fn push_frame(&self, feature: &str) -> Option<(Vec3, Vec3)> {
        let ours = self.gizmo.key.strip_prefix(feature).is_some_and(|k| k.starts_with(' '));
        ours.then_some((self.gizmo.pivot, self.gizmo.normal)).filter(|(_, n)| n.length_squared() > 0.5)
    }

    /// Drops the cached pivot and takes it again from the bodies as they stand, before the tool's feature builds.
    pub(super) fn gizmo_reset(&mut self) {
        self.gizmo = Gizmo::default();
        self.reach = None;
        self.move_preview = self.move_preview.take().and_then(|p| if p.dragging { p.released(None) } else { Some(p) });
        self.gizmo_target();
    }

    pub(in crate::viewport) fn world_per_px(&self, at: Vec3) -> Option<f32> {
        let right = self.win.camera.view().row(0).truncate().normalize();
        let (a, b) = (self.to_screen(at)?, self.to_screen(at + right)?);
        let d = ((b.x - a.x).as_f32().powi(2) + (b.y - a.y).as_f32().powi(2)).sqrt();
        (d > 1e-6).then(|| 1.0 / d)
    }

    /// extrudeTool.ts placeHandle keeps the extrude's handles at full size, the others shrink over a small model.
    fn push_scale_at(&self, kind: Kind, world_per_px: f32) -> f32 {
        if kind == Kind::Extrude {
            return 1.0;
        }
        push_scale((!self.scene.bodies.is_empty()).then_some(self.radius * 2.0), world_per_px)
    }

    pub(super) fn gizmo_shapes(&self, kind: Kind, f: &Value, at: Vec3) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let wpp = self.world_per_px(at)?;
        let screen = |w: &Vec3| self.to_screen(*w).map(|p| Vec2::new(p.x.as_f32(), p.y.as_f32()));
        let lines = match kind.along_normal() {
            true => {
                let n = if parts::push_tone(kind, f).0 { -self.gizmo.normal } else { self.gizmo.normal };
                let mut out = outline_along(at, n, wpp, self.push_scale_at(kind, wpp));
                if let Some(c) = (kind == Kind::Extrude).then(|| taper_at(f, at, n, wpp)).flatten() {
                    out.push((Handle::Taper, taper_arc(c, self.gizmo.side, n, wpp)));
                }
                if kind == Kind::Datum {
                    let rings = (0..3).filter(|k| !datum::locked(f, *k));
                    out.extend(
                        rings.map(|k| (Handle::Ring(k), datum::ring(at, self.gizmo.turns[k], datum::RING_PX * wpp))),
                    );
                }
                out
            }
            false => outline(kind, at, wpp),
        };
        // Neither a copy nor a sketch can carry a resize, FundaCAD 1 hides their cubes too.
        let fixed = f.get("type").and_then(Value::as_str) == Some("duplicate") || tools::sketch_move::carries(f);
        let id = f.get("id").and_then(Value::as_str).unwrap_or_default();
        let driven = |h: Handle| {
            let field = handle_field(kind, h);
            field.zip(self.doc()).is_some_and(|(k, d)| crate::inspector::binding(d, id, k).is_some())
        };
        lines
            .iter()
            .filter(|(h, _)| !driven(*h))
            .filter(|(h, _)| !(fixed && matches!(h, Handle::Cube(_))))
            .map(|(h, line)| {
                // A face press starts this tool mid-gesture. Its tip must still be under the pointer.
                if matches!(h, Handle::Push(_)) && f.get("type").and_then(Value::as_str) == Some("press-pull") {
                    let axis = if parts::push_tone(kind, f).0 { -self.gizmo.normal } else { self.gizmo.normal };
                    let (root, tip) = self.face_handle_px(at, axis)?;
                    let origin = self.win.bounds.origin;
                    let offset = Vec2::new(origin.x.as_f32(), origin.y.as_f32());
                    return Some((*h, vec![root + offset, tip + offset]));
                }
                let l = line.iter().map(screen).collect::<Option<Vec<_>>>()?;
                Some((*h, if matches!(h, Handle::Cube(_)) { parts::hull(&l) } else { l }))
            })
            .collect()
    }

    /// A reading of the cursor for `handle`: a length along an arrow or a cube's axis, degrees about a ring or a
    /// circular axis.
    fn gizmo_reading(&self, kind: Kind, handle: Handle, at: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (o, d) = self.ray_at(position);
        let (axis, angular) = match handle {
            Handle::Ring(k) if kind == Kind::Datum => (self.gizmo.turns[k], true),
            Handle::Taper => (self.gizmo.side, false),
            _ if kind.along_normal() => (self.gizmo.normal, false),
            Handle::Arrow(k) => (AXES[k], kind == Kind::Circular),
            Handle::Ring(k) => (AXES[k], true),
            Handle::Cube(k) => (AXES[k], false),
            Handle::Plane(_) | Handle::Origin | Handle::Push(_) | Handle::Free => return None,
        };
        if !angular && kind.along_normal() && handle != Handle::Taper {
            // Straight down the arrow the axis alone reads nothing.
            return self.push_travel(at, axis, position).map(f64::from);
        }
        if !angular {
            return super::drag::axis_travel(at, axis, o, d).map(f64::from);
        }
        Some(angle_at(self.plane_point(at, axis, position)?, at, axis))
    }

    /// Where the cursor's ray meets the plane through `at` square to `normal`, none edge on, where a pixel of mouse
    /// would be an unbounded slide or turn.
    fn plane_point(&self, at: Vec3, normal: Vec3, position: Point<Pixels>) -> Option<Vec3> {
        let (o, d) = self.ray_at(position);
        let facing = d.dot(normal);
        (facing.abs() >= 0.12).then(|| o + d * ((at - o).dot(normal) / facing))
    }

    fn step_label(kind: Kind, handle: Handle, world_per_px: f32, fine: bool) -> Option<String> {
        let turn = if fine { 1.0 } else { TURN_STEP };
        match (kind, handle) {
            (_, Handle::Origin) | (Kind::Datum, Handle::Ring(_)) => None,
            // `fine` is Ctrl here, Shift picked the origin at the press, and Ctrl drops the snap.
            (_, Handle::Free) if fine => None,
            (_, Handle::Free) => Some(crate::edgedrag::fmt_length(feel::step(kind, world_per_px, false))),
            (Kind::Move, Handle::Ring(_)) | (Kind::Circular, _) => Some(feel::format_turn(turn)),
            (Kind::Extrude, Handle::Push(_)) => None,
            (Kind::Draft, _) | (Kind::Extrude, Handle::Taper) => {
                Some(feel::format_turn(if fine { DRAFT_STEP / 10.0 } else { DRAFT_STEP }))
            }
            _ => Some(crate::edgedrag::fmt_length(feel::step(kind, world_per_px, fine))),
        }
    }

    /// A cube's scale feature as the press finds it: the one this run already wrote, or a new one.
    fn resize_start(&self, f: &Value) -> Option<Resize> {
        let tool = self.tool.as_ref()?;
        let doc = self.doc()?;
        let c = parts::companion(doc, &tool.before, f.get("id")?.as_str()?);
        let id = match c.and_then(|c| c.get("id")).and_then(Value::as_str) {
            Some(id) => id.to_string(),
            None => tools::next_id(doc),
        };
        let from = parts::factors(c);
        let about = c.and_then(|c| vec3(c.get("about"))).unwrap_or(self.gizmo.pivot);
        let (lo, hi) = tools::sources_extent(f, &self.shown_bodies())?;
        let extent = [0, 1, 2].map(|k| f64::from(hi[k] - lo[k]) / from[k].abs().max(parts::MIN_SCALE));
        Some(Resize { id, from, about, extent })
    }

    /// extrudeTool.ts's grab over the depth arrow or the taper and grabbing while one is held.
    pub(super) fn gizmo_cursor(&self) -> Option<gpui::CursorStyle> {
        if let Some(c) = self.blend_handle_cursor() {
            return Some(c);
        }
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = tools::feature(self.doc()?, &tool.feature)?;
        if kind(f) != Some(Kind::Extrude) {
            return None;
        }
        match &self.gizmo.drag {
            Some(_) => Some(gpui::CursorStyle::ClosedHand),
            None => self.gizmo.hover.map(|_| gpui::CursorStyle::OpenHand),
        }
    }

    pub(super) fn face_arrow_held(&self) -> bool {
        self.radial_held() || self.gizmo.drag.as_ref().is_some_and(|d| d.start["type"] == "press-pull")
    }

    pub(super) fn gizmo_dragging(&self) -> bool {
        self.gizmo.drag.is_some() || self.blend_handle_held()
    }

    pub(super) fn gizmo_press(&mut self, position: Point<Pixels>, mods: &Modifiers, cx: &mut Context<Self>) -> bool {
        if self.blend_handle_press(position, cx) {
            return true;
        }
        if self.tool.is_none() {
            return self.ambient_press(position, mods, cx);
        }
        let Some((kind, mut f, at)) = self.gizmo_target() else { return false };
        // As extrudeTool.ts, a modified press goes past the arrow and taper, so Ctrl-click on an area regathers it.
        if kind == Kind::Extrude && (mods.control || mods.platform || mods.shift) {
            return false;
        }
        let Some(shapes) = self.gizmo_shapes(kind, &f, at) else { return false };
        let Some(handle) = self.gizmo_hit(kind, &shapes, at, position) else { return false };
        let handle = match handle {
            Handle::Origin if kind == Kind::Move => free::centre_grab(mods.shift),
            h => h,
        };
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
        // As extrudeTool.ts, the taper is read along its axis through the far face, and taking it freezes the depth.
        let at = match handle {
            Handle::Taper => {
                self.gizmo.held = true;
                arrow_at(kind, &f, self.gizmo.pivot, self.gizmo.normal, self.gizmo.lever).unwrap_or(self.gizmo.pivot)
            }
            _ => anchor(kind, &f, self.gizmo.pivot),
        };
        let axis = match handle {
            Handle::Ring(k) if kind == Kind::Datum => self.gizmo.turns[k],
            Handle::Ring(k) => AXES[k],
            _ => Vec3::ZERO,
        };
        let ring_px = if kind == Kind::Datum { datum::RING_PX } else { feel::RING };
        let edge_on = match handle {
            Handle::Ring(_) => self.ring_edge_on(at, axis, ring_px, position),
            _ => None,
        };
        let first = match edge_on {
            Some((_, grab)) => grab,
            None if kind == Kind::Extrude && matches!(handle, Handle::Push(_)) => {
                self.extrude_reading(at, position).unwrap_or(0.0)
            }
            None => self.gizmo_reading(kind, handle, at, position).unwrap_or(0.0),
        };
        let point = match handle {
            Handle::Plane(n) => self.plane_point(at, AXES[n], position).unwrap_or(at),
            Handle::Free => {
                let (o, d) = self.ray_at(position);
                free::view_plane_point(o, d, at, self.facing()).unwrap_or(at)
            }
            _ => at,
        };
        let points = if handle == Handle::Free { self.free_points(&f) } else { Vec::new() };
        let resize = matches!(handle, Handle::Cube(_)).then(|| self.resize_start(&f)).flatten();
        let loose = handle == Handle::Free && free::loose(mods);
        let step = Self::step_label(kind, handle, self.world_per_px(at).unwrap_or(0.1), loose);
        let kept = (self.gizmo.last, self.gizmo.free_dir, self.gizmo.snapped);
        if kind == Kind::Move {
            self.gizmo.last = free::last_at_press(self.gizmo.last, handle);
        }
        let down = Vec2::new(position.x.as_f32(), position.y.as_f32());
        self.gizmo.drag = Some(Drag {
            handle,
            start: f,
            at,
            last: first,
            travel: 0.0,
            first,
            point,
            turned: 0.0,
            axis,
            step,
            resize,
            pressed: if kind == Kind::Move { self.doc().cloned() } else { None },
            edge_on: edge_on.map(|(e, _)| e),
            down,
            moved: false,
            cursor: down,
            points,
            snapped: false,
            pivot: self.gizmo.pivot,
            kept,
        });
        cx.notify();
        true
    }

    pub(super) fn gizmo_hit(
        &self,
        kind: Kind,
        shapes: &[(Handle, Vec<Vec2>)],
        at: Vec3,
        position: Point<Pixels>,
    ) -> Option<Handle> {
        let push = self.world_per_px(at).map_or(1.0, |w| self.push_scale_at(kind, w));
        hit(shapes, Vec2::new(position.x.as_f32(), position.y.as_f32()), push)
    }

    pub(super) fn gizmo_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.blend_handle_move(e.position, e.modifiers.shift, cx) {
            return true;
        }
        // A drag outlives its tool when a key ends the tool or swaps the document under a held button, and its next
        // write would land on a document that no longer runs it.
        let stale = self.gizmo.drag.as_ref().is_some_and(|d| self.drag_stale(d));
        if stale {
            self.gizmo.drag = None;
            self.reach = None;
            self.move_preview =
                self.move_preview.take().and_then(|p| if p.dragging { p.released(None) } else { Some(p) });
            cx.notify();
            return false;
        }
        let Some(drag) = &self.gizmo.drag else {
            if e.pressed_button.is_none() {
                let hover = self.shown_gizmo().and_then(|(kind, f, at)| {
                    let shapes = self.gizmo_shapes(kind, &f, at)?;
                    self.gizmo_hit(kind, &shapes, at, e.position)
                });
                if hover != self.gizmo.hover {
                    self.gizmo.hover = hover;
                    cx.notify();
                }
                // As extrudeTool.ts, the depth holds while a handle is under the cursor, so it can be grabbed.
                if hover.is_none() {
                    self.extrude_follow(e.position, cx);
                }
            }
            return false;
        };
        let Some(kind) = kind(&drag.start) else { return false };
        let (handle, at) = (drag.handle, drag.at);
        let cursor = Vec2::new(e.position.x.as_f32(), e.position.y.as_f32());
        let moved = drag.moved || cursor.distance(drag.down) > DRAG_SLOP_PX;
        if let Some(drag) = &mut self.gizmo.drag {
            drag.moved = moved;
            drag.cursor = cursor;
        }
        let wpp = self.world_per_px(at).unwrap_or(0.1);
        let fine = if handle == Handle::Free { free::loose(&e.modifiers) } else { e.modifiers.shift };
        let label = Self::step_label(kind, handle, wpp, fine);
        if let Some(drag) = &mut self.gizmo.drag {
            if drag.step != label {
                drag.step = label;
                cx.notify();
            }
        }
        let step = feel::step(kind, wpp, fine);
        match handle {
            Handle::Origin => {
                self.origin_drag(e.position, cx);
                return true;
            }
            Handle::Free => {
                self.free_drag(e.position, &e.modifiers, cx);
                return true;
            }
            Handle::Plane(n) => {
                let Some(p) = self.plane_point(at, AXES[n], e.position) else { return true };
                let Some(drag) = &self.gizmo.drag else { return true };
                let start = drag.start.clone();
                let next = parts::slid(&start, self.gizmo.pivot, n, (p - drag.point).as_dvec3(), step);
                self.gizmo_step(&start, &next, cx);
                return true;
            }
            Handle::Cube(k) => {
                let Some(reading) = self.gizmo_reading(kind, handle, at, e.position) else { return true };
                self.resize(k, reading, step, cx);
                return true;
            }
            _ => {}
        }
        let reading = match self.gizmo.drag.as_ref().and_then(|d| d.edge_on.map(|edge| (edge, d.first))) {
            Some((edge, first)) => edge.degrees(cursor).map(|d| first + d),
            None if kind == Kind::Extrude && matches!(handle, Handle::Push(_)) => self.extrude_reading(at, e.position),
            None => self.gizmo_reading(kind, handle, at, e.position),
        };
        let Some(reading) = reading else { return true };
        let Some(drag) = &mut self.gizmo.drag else { return true };
        let angular = matches!(handle, Handle::Ring(_)) || kind == Kind::Circular;
        drag.travel = edge_on::advance(drag.travel, reading, drag.last, angular && drag.edge_on.is_none());
        drag.last = reading;
        if matches!(handle, Handle::Ring(_)) {
            drag.turned = snap(drag.travel, if fine { 1.0 } else { TURN_STEP });
        }
        let next = match (kind, handle) {
            (Kind::Datum, Handle::Ring(k)) => {
                let (next, turned) = datum::turned(&drag.start, k, drag.travel, datum::step(fine, e.modifiers.alt));
                drag.turned = turned;
                next
            }
            (Kind::Extrude, Handle::Taper) => tapered(&drag.start, drag.travel, fine),
            _ if kind.along_normal() => pushed(kind, &drag.start, self.gizmo.lever, drag.travel, step, fine),
            _ => dragged(kind, &drag.start, self.gizmo.pivot, handle, drag.travel, step, fine),
        };
        let start = drag.start.clone();
        let id = start.get("id").and_then(Value::as_str).unwrap_or_default();
        let shown = self.doc().and_then(|d| tools::feature(d, id)).cloned();
        let revision = self.gizmo_step(&start, &next, cx);
        if let Some(shown) = shown.filter(|f| matches!(handle, Handle::Push(_)) && super::reach::stretches(f)) {
            self.reach_step(&shown, &next, revision, [self.gizmo.pivot, self.gizmo.normal]);
        }
        true
    }

    /// moveTool.ts's cube drag: the factor grows with the cursor's distance out along the axis, and the extent lands
    /// on whole slide steps.
    fn resize(&mut self, k: usize, reading: f64, step: f64, cx: &mut Context<Self>) {
        let Some(drag) = &self.gizmo.drag else { return };
        let (Some(r), Some(id)) = (&drag.resize, drag.start.get("id").and_then(Value::as_str)) else { return };
        if drag.first.abs() < 1e-9 {
            return;
        }
        let mut s = r.from;
        s[k] = parts::snap_scale_factor(r.from[k] * reading / drag.first, r.extent[k], step).max(parts::MIN_SCALE);
        let (id, sid, about) = (id.to_string(), r.id.clone(), r.about);
        if self.doc().map(|d| parts::factors(tools::feature(d, &sid))) == Some(s) {
            return;
        }
        if let Err(e) = self.edit_in_tool(move |d| parts::set_companion(d, &id, &sid, s, about), cx) {
            self.refuse(e, cx);
        }
    }

    /// The running body move's resize factors for the card, 1 where the cubes wrote nothing. None for a copy, which
    /// cannot carry one, for any other tool, and while a pick is armed, when the cubes hide and the rollback marker
    /// holds the move back.
    pub fn move_factors(&self) -> Option<[f64; 3]> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let doc = self.doc()?;
        let f = tools::feature(doc, &tool.feature)?;
        let ours = f.get("type").and_then(Value::as_str) == Some("move")
            && kind(f) == Some(Kind::Move)
            && !tools::sketch_move::carries(f);
        ours.then(|| parts::factors(parts::companion(doc, &tool.before, &tool.feature)))
    }

    /// A factor typed into the card, written as a cube drag writes it: into the scale just before the move, taken out
    /// again once every factor is 1.
    pub fn set_move_factor(&mut self, k: usize, v: f64, cx: &mut Context<Self>) -> Result<(), String> {
        let mut s = self.move_factors().ok_or("no body move is running")?;
        s[k] = v.max(parts::MIN_SCALE);
        self.set_move_factors(s, cx)
    }

    /// All three factors in one edit, so they undo as one step.
    pub fn set_move_factors(&mut self, s: [f64; 3], cx: &mut Context<Self>) -> Result<(), String> {
        let from = self.move_factors().ok_or("no body move is running")?;
        let tool = self.tool.as_ref().ok_or("no tool is running")?;
        let doc = self.doc().ok_or("no document is open")?;
        let f = tools::feature(doc, &tool.feature).ok_or("the move is gone")?.clone();
        let r = self.resize_start(&f).ok_or("the move has no bodies to resize")?;
        if s == from {
            return Ok(());
        }
        let (id, sid, about) = (tool.feature.clone(), r.id, r.about);
        self.edit_in_tool(move |d| parts::set_companion(d, &id, &sid, s, about), cx).map(|_| ())
    }

    /// pointSnap.ts under the origin dot: a corner, an edge middle or the face centre near the cursor, else the
    /// point on the face, else the cursor on the plane facing the camera through the dot.
    fn origin_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &self.gizmo.drag else { return };
        let f = drag.start.clone();
        let cursor = Vec2::new(position.x.as_f32(), position.y.as_f32());
        let (o, d) = self.ray_at(position);
        let mut cands: Vec<(Vec3, parts::PointKind)> = Vec::new();
        for b in &self.scene.bodies {
            cands.extend(parts::edge_points(&super::edges::polylines(&b.source)));
        }
        if let Some(h) = self.pick_ray(o, d) {
            let centre = self.scene.bodies.get(h.body).and_then(|b| face_centre(b, h.face));
            cands.extend(centre.map(|c| (c, parts::PointKind::Centre)));
            cands.push((h.point, parts::PointKind::Surface));
        }
        let to = |p: Vec3| self.to_screen(p).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()));
        let (p, snapped) = match parts::pick_point(&cands, to, cursor, super::placing::SNAP_PX) {
            Some((p, kind)) => (p, kind != parts::PointKind::Surface),
            None => {
                let facing = self.win.camera.view().row(2).truncate().normalize();
                let Some(p) = self.plane_point(anchor(Kind::Move, &f, self.gizmo.pivot), facing, position) else {
                    return;
                };
                (p, false)
            }
        };
        self.gizmo.pivot = pivot_of(Kind::Move, &f, p);
        self.gizmo.snapped = snapped;
        cx.notify();
    }

    pub(super) fn gizmo_apply(&mut self, f: &Value, cx: &mut Context<Self>) -> Option<u64> {
        let id = f.get("id").and_then(Value::as_str).map(str::to_string)?;
        if self.doc().and_then(|d| tools::feature(d, &id)) == Some(f) {
            return None;
        }
        let f = f.clone();
        self.edit(move |d| tools::replace(d, &id, f.clone()), cx).unwrap_or_else(|e| {
            self.refuse(e, cx);
            None
        })
    }

    /// A copy cannot carry a resize, its scale would resize the originals, so turning Copy on takes out the scale the
    /// cubes wrote, as moveTarget.ts bodyMoveFeatures leaves it out of a copy.
    pub(super) fn gizmo_settle_copy(&mut self, cx: &mut Context<Self>) {
        let Some(tool) = self.tool.as_ref() else { return };
        let Some(doc) = self.doc() else { return };
        let Some(f) = tools::feature(doc, &tool.feature) else { return };
        if f.get("type").and_then(Value::as_str) != Some("duplicate") {
            return;
        }
        let Some(sid) = parts::companion(doc, &tool.before, &tool.feature).and_then(|c| c.get("id")?.as_str()) else {
            return;
        };
        let (id, sid) = (tool.feature.clone(), sid.to_string());
        // Disarmed first, so the rollback marker arming holds back is the one the removal shifts.
        if tool.arm.is_some() {
            self.set_arm(None, cx);
        }
        let Some(session) = self.session.as_mut() else { return };
        match session.edit(move |d| parts::set_companion(d, &id, &sid, [1.0; 3], Vec3::ZERO)) {
            Ok(Some(_)) => self.win.changes += 1,
            Ok(None) => {}
            Err(e) => self.refuse(e, cx),
        }
        cx.notify();
    }

    fn drag_stale(&self, d: &Drag) -> bool {
        let id = d.start.get("id").and_then(Value::as_str);
        self.tool.as_ref().is_none_or(|t| t.arm.is_some() || Some(t.feature.as_str()) != id)
    }

    pub(super) fn gizmo_release(&mut self, cx: &mut Context<Self>) {
        if self.blend_handle_release(cx) {
            return;
        }
        let Some(drag) = self.gizmo.drag.take() else { return };
        self.depth_let_go(cx);
        let stale = self.drag_stale(&drag);
        self.move_preview_release(!stale, cx);
        if stale {
            self.reach = None;
        }
        if !stale && typed::rebases(drag.handle, drag.pressed.as_ref(), self.doc()) {
            self.move_released();
        }
        let id = drag.start.get("id").and_then(Value::as_str);
        let now = self.doc().zip(id).and_then(|(d, id)| tools::feature(d, id));
        match released(drag.handle, drag.moved, &drag.start, now) {
            Release::Finish if !stale => return self.finish(true, cx),
            Release::Hold if !stale => self.gizmo.held = true,
            _ => {}
        }
        cx.notify();
    }

    /// Esc while the centre is held: a free drag drops its preview and leaves the bodies where the press found them,
    /// an origin drag puts the pivot back. False for any other drag, whose Esc ends the tool as before.
    pub(in crate::viewport) fn gizmo_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.gizmo.drag.as_ref().filter(|d| matches!(d.handle, Handle::Free | Handle::Origin)) else {
            return false;
        };
        let (handle, pivot, start) = (drag.handle, drag.pivot, drag.start.clone());
        (self.gizmo.last, self.gizmo.free_dir, self.gizmo.snapped) = drag.kept;
        self.gizmo.drag = None;
        match handle {
            // A copy previews nothing, each step was written.
            Handle::Free if !super::move_preview::previews(&start) => drop(self.gizmo_apply(&start, cx)),
            Handle::Free => {
                // A preview still waiting on an earlier write shows `now` until that write lands.
                if let Some(p) = self.move_preview.as_mut().filter(|p| p.dragging) {
                    p.now = start;
                }
                self.move_preview_release(false, cx);
            }
            _ => self.gizmo.pivot = pivot,
        }
        cx.notify();
        true
    }

    /// The cursor while a body move's handle is dragged, which its value chip follows, and the view it stays inside.
    pub fn move_drag_cursor(&self) -> Option<(Vec2, gpui::Bounds<Pixels>)> {
        let d = self.gizmo.drag.as_ref().filter(|d| d.moved && kind(&d.start) == Some(Kind::Move))?;
        Some((d.cursor, self.win.bounds))
    }

    /// The tool card's line for the gizmo: the step a drag snaps to, or what Move's handles do.
    pub fn gizmo_prompt(&self) -> Option<String> {
        if let Some(d) = &self.gizmo.drag {
            return d.step.as_ref().map(|s| match d.handle {
                Handle::Free => crate::i18n::tr!("tool.move.freeStep", step = s),
                _ => crate::i18n::tr!("tool.move.step", step = s),
            });
        }
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = tools::feature(self.doc()?, &tool.feature)?;
        if let Some(m) = &tool.moved {
            let leaves = if m.detached.is_empty() { "no" } else { "yes" };
            return Some(crate::i18n::tr!("tool.sketchMove.prompt", leaves = leaves));
        }
        let copy = f.get("type").and_then(Value::as_str) == Some("duplicate");
        (kind(f)? == Kind::Move).then(|| crate::i18n::tr!("tool.move.bodyIdle", resize = !copy))
    }
}

/// The area weighted centre of face `face` of `b`.
pub(super) fn face_centre(b: &super::scene::SceneBody, face: u32) -> Option<Vec3> {
    let at = |i: u32| b.vertices.get(i as usize).map(|v| (v.face, Vec3::from(v.position)));
    let tris: Vec<[Vec3; 3]> = b
        .indices
        .chunks_exact(3)
        .filter_map(|t| {
            let [(fa, p0), (_, p1), (_, p2)] = [at(t[0])?, at(t[1])?, at(t[2])?];
            (fa == face).then_some([p0, p1, p2])
        })
        .collect();
    parts::centre(&tris)
}

impl Gizmo {
    /// The pushed face's arrow root and normal, while the frame is still the one taken for `feature`.
    pub(super) fn push_frame(&self, feature: &str, f: &Value) -> Option<(Vec3, Vec3)> {
        self.key.starts_with(&format!("{feature} ")).then_some(())?;
        Some((arrow_at(Kind::OffsetFace, f, self.pivot, self.normal, self.lever)?, self.normal))
    }
}
