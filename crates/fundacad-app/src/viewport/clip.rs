//! FundaCAD 1's clipPlanes.ts: near and far fitted to the content. Near is a share of the pivot distance moved out
//! toward the nearest part seen, far never cuts the content's box, and the grid's reach sets their floors.

use std::cell::RefCell;

use glam::{DVec3, Vec3};

use super::camera::Camera;
use super::scene::Scene;

#[cfg(test)]
#[path = "clip_tests.rs"]
pub(crate) mod tests;

/// Millimetres throughout, as clipPlanes.ts.
const NEAR_AT_REST: f32 = 0.1;
const NEAR_FRACTION: f32 = 0.05;
const NEAR_FLOOR: f32 = 1e-4;
const NEAR_GAP_FRACTION: f32 = 0.5;
const NEAR_DISTANCE_CAP: f32 = 0.01;
const FAR_AT_REST: f32 = 10000.0;
const FAR_FACTOR: f32 = 8.0;
const ORTHO_DEPTH_FACTOR: f32 = 30.0;
/// anchor.ts visibleNearDepth widens the frustum this much, so a part on the edge still counts.
const SEEN_SLACK: f32 = 1.02;
/// limits.ts closest approach: MIN_PERSP_DIST with no content, never under MIN_DISTANCE_FLOOR with it.
const MIN_PERSP_DIST: f32 = 0.02;
const MIN_DISTANCE_FLOOR: f32 = 2e-3;
/// clipPlanes.ts zoom out: a ball spanning a 25th of the view (about 30 px), 5000 with nothing built, never under 50,
/// nor over 1e6 unless the 12 radii a fit in a tall narrow window needs are more.
const ZOOM_OUT_FACTOR: f32 = 25.0;
const ZOOM_OUT_EMPTY: f32 = 5000.0;
const ZOOM_OUT_MIN: f32 = 50.0;
const ZOOM_OUT_CEILING: f32 = 1e6;
const FIT_ROOM: f32 = 12.0;

type Box3 = (Vec3, Vec3);

#[derive(Default)]
struct Content {
    whole: Option<Box3>,
    parts: Vec<Box3>,
    /// What only the planes have to hold, a picture's props.
    props: Vec<Box3>,
    revision: u64,
}

impl Content {
    fn drawn(&self) -> Option<Box3> {
        union(self.whole.iter().chain(&self.props).copied())
    }
}

fn union(boxes: impl Iterator<Item = Box3>) -> Option<Box3> {
    boxes.reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
}

#[derive(Clone, PartialEq)]
struct Key {
    cam: Camera,
    aspect: f32,
    fov: f32,
    ortho: bool,
    revision: u64,
}

// Per thread like the field of view, so tests running side by side keep their own.
thread_local! {
    static CONTENT: RefCell<Content> = RefCell::default();
    static LAST: RefCell<Option<(Key, (f32, f32))>> = const { RefCell::new(None) };
    static VIEW_HEIGHT: std::cell::Cell<f32> = const { std::cell::Cell::new(1000.0) };
}

/// The view's height in logical pixels, which the closest approach is measured in.
pub fn set_view_height(px: f32) {
    if px.is_finite() && px > 0.0 {
        VIEW_HEIGHT.set(px);
    }
}

/// How close the eye may come to what it zooms toward or reseats on, FundaCAD 1's limits.minDistance: one pixel
/// spans at least ten f32 steps of the content's coordinates, so a view closer in does not shake as they round.
pub fn min_distance() -> f32 {
    let Some((lo, hi)) = CONTENT.with_borrow(|c| c.whole) else { return MIN_PERSP_DIST };
    let m = lo.abs().max(hi.abs()).max_element();
    let m = if m.is_finite() { m } else { 0.0 };
    let quantum = m * 2f32.powi(-24);
    MIN_DISTANCE_FLOOR.max(10.0 * quantum * VIEW_HEIGHT.get() / (2.0 * super::camera::half_tan()))
}

pub fn max_view_half_height(radius: f32) -> f32 {
    if !(radius.is_finite() && radius > 0.0) {
        return ZOOM_OUT_EMPTY;
    }
    ZOOM_OUT_MIN.max(ZOOM_OUT_CEILING.min(radius * ZOOM_OUT_FACTOR)).max(radius * FIT_ROOM)
}

/// The farthest the eye may sit from its target, FundaCAD 1's limits.maxScale over the half view height per unit of
/// distance. The radius is the content box's bounding sphere, half its diagonal.
pub fn max_distance() -> f32 {
    let radius = CONTENT.with_borrow(|c| c.whole).map_or(0.0, |(lo, hi)| (hi - lo).length() * 0.5);
    max_view_half_height(radius) / super::camera::half_tan()
}

/// FundaCAD 1's clampScale: the ceiling wins when content far off the origin lifts the floor over it.
pub fn clamp_distance(d: f32) -> f32 {
    d.max(min_distance()).min(max_distance())
}

/// The bodies the planes fit, FundaCAD 1's setContentBox with the model's box and each body's, and the stress
/// overlay's body, which the scene leaves out while it stands in for it.
pub fn set_content(scene: &Scene, stress: Option<Box3>) {
    let mut parts: Vec<Box3> =
        scene.bodies.iter().filter_map(|b| super::scene::span(b.vertices.iter().map(|v| v.position()))).collect();
    parts.extend(stress);
    set_boxes(parts);
}

/// Each body's box, or the whole model's when there are none, as FundaCAD 1's zoomSnap bounds a landing by.
pub fn parts() -> Vec<Box3> {
    CONTENT.with_borrow(|c| if c.parts.is_empty() { c.whole.into_iter().collect() } else { c.parts.clone() })
}

pub fn set_boxes(parts: Vec<Box3>) {
    CONTENT.with_borrow_mut(|c| {
        c.whole = union(parts.iter().copied());
        c.parts = parts;
        c.revision += 1;
    });
}

/// The props' boxes, which the planes hold but which do not change how far one can zoom.
pub fn set_props(props: Vec<Box3>) {
    CONTENT.with_borrow_mut(|c| {
        c.props = props;
        c.revision += 1;
    });
}

/// Near and far for `cam` in a view `aspect` wide, as distances along the view axis from the eye. Orthographic
/// planes may lie behind the eye, so its near can be negative.
pub fn planes(cam: &Camera, aspect: f32, ortho: bool) -> (f32, f32) {
    let fov = super::camera::fov_y();
    let revision = CONTENT.with_borrow(|c| c.revision);
    let key = Key { cam: cam.clone(), aspect, fov, ortho, revision };
    if let Some(hit) = LAST.with_borrow(|l| l.as_ref().filter(|(k, _)| *k == key).map(|(_, p)| *p)) {
        return hit;
    }
    let got = CONTENT.with_borrow(|c| {
        let (zmin, zmax) = depth_range(cam, c.drawn());
        if ortho {
            ortho_clip(cam.distance * (fov * 0.5).tan(), zmin, zmax)
        } else {
            let mut seen = if c.parts.is_empty() { f32::NAN } else { seen_near_depth(cam, aspect, fov, &c.parts) };
            if !c.props.is_empty() {
                seen = seen.min(seen_near_depth(cam, aspect, fov, &c.props));
            }
            persp_clip(cam.distance, if seen.is_finite() { seen } else { zmin }, zmax)
        }
    });
    LAST.set(Some((key, got)));
    got
}

/// anchor.ts orthoBack: how far behind the eye an orthographic ray starts to see all the content. Nearer than the
/// near plane, whose depth would cost a tiny view its f32 precision.
pub fn ortho_back(cam: &Camera) -> f32 {
    let (lo, _) = CONTENT.with_borrow(|c| depth_range(cam, c.drawn()));
    let d = cam.distance;
    d.max(if lo.is_finite() { -lo + d * 0.01 } else { 0.0 })
}

/// How far behind the eye an orthographic picking ray starts: on the near plane drawn, as three.js's setFromCamera
/// starts FundaCAD 1's picks, so a sketch or datum plane drawn behind the content stays pickable. Held to 100 pivot
/// distances, as before the planes were fitted, so a tiny view keeps its f32 precision.
pub fn ortho_ray_back(cam: &Camera, aspect: f32) -> f32 {
    let (near, _) = planes(cam, aspect, true);
    ortho_back(cam).max((-near).min(cam.distance * 100.0))
}

/// The factor on the shaders' fixed clip space nudges toward the eye (datums, edge lines, reference images), so they
/// keep the world size they were tuned at with the old planes, a hundredth and 100 pivot distances, rather than
/// growing with the far to near ratio of the fitted ones.
pub fn depth_bias(cam: &Camera, aspect: f32, ortho: bool) -> f32 {
    let (near, far) = planes(cam, aspect, ortho);
    let d = cam.distance;
    let scale = if ortho {
        200.0 * d / (far - near)
    } else {
        let old = (d * 0.01).max(1e-4);
        (1.0 / old - 1.0 / (d * 100.0)) / (1.0 / near - 1.0 / far)
    };
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub fn persp_near(distance: f32, gap: f32) -> f32 {
    if !(distance.is_finite() && distance > 0.0) {
        return NEAR_AT_REST;
    }
    let base = NEAR_AT_REST.min(NEAR_FLOOR.max(distance * NEAR_FRACTION));
    if !(gap.is_finite() && gap > 0.0) {
        return base;
    }
    base.max((gap * NEAR_GAP_FRACTION).min(distance * NEAR_DISTANCE_CAP))
}

pub fn persp_far(distance: f32) -> f32 {
    if !(distance.is_finite() && distance > 0.0) {
        return FAR_AT_REST;
    }
    FAR_AT_REST.max(distance * FAR_FACTOR)
}

/// The content spans depths `zmin` to `zmax` from the eye, NaN without content. Far never cuts it, and near moves
/// out toward it only as far as the gap in front allows.
pub fn persp_clip(distance: f32, zmin: f32, zmax: f32) -> (f32, f32) {
    let gap = if zmin.is_finite() && zmin > 0.0 { zmin } else { 0.0 };
    let near = persp_near(distance, gap);
    let reach = if zmax.is_finite() && zmax > 0.0 { zmax * 1.05 } else { 0.0 };
    (near, persp_far(distance).max(reach).max(near * 2.0))
}

fn ortho_depth(half_height: f32) -> f32 {
    if !(half_height.is_finite() && half_height > 0.0) {
        return FAR_AT_REST;
    }
    FAR_AT_REST.max(half_height * ORTHO_DEPTH_FACTOR)
}

/// The usual depth either side of the eye, widened to hold the whole content box, which can lie behind it.
pub fn ortho_clip(half_height: f32, zmin: f32, zmax: f32) -> (f32, f32) {
    let depth = ortho_depth(half_height);
    let pad = depth * 0.01;
    let near = if zmin.is_finite() { (-depth).min(zmin - pad) } else { -depth };
    let far = if zmax.is_finite() { depth.max(zmax + pad) } else { depth };
    (near, far)
}

fn corners((lo, hi): Box3) -> impl Iterator<Item = Vec3> {
    (0..8).map(move |i| Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), hi, lo))
}

/// anchor.ts boxDepthRange: the depths of the box's corners from the eye, least and most, NaN for none.
pub fn depth_range(cam: &Camera, whole: Option<Box3>) -> (f32, f32) {
    let Some(b) = whole else { return (f32::NAN, f32::NAN) };
    let (eye, fwd) = (cam.eye(), (cam.target - cam.eye()).normalize_or_zero());
    corners(b).map(|c| (c - eye).dot(fwd)).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), z| (a.min(z), b.max(z)))
}

/// anchor.ts visibleNearDepth: the least depth at which any part's box is inside the frustum, NaN for none. A box
/// wholly in front counts from its nearest corner, which may be off screen, so the answer never passes a part.
/// Note: a big assembly's union box reaches the eye plane long before any part does, so near goes by the parts.
pub fn seen_near_depth(cam: &Camera, aspect: f32, fov: f32, parts: &[Box3]) -> f32 {
    let view = cam.view();
    let (right, up) = (view.row(0).truncate().as_dvec3(), view.row(1).truncate().as_dvec3());
    let fwd = (-view.row(2).truncate()).as_dvec3();
    let eye = cam.eye().as_dvec3();
    let ty = f64::from((fov * 0.5).tan() * SEEN_SLACK);
    let tx = ty * f64::from(if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 });
    let mut best = f64::INFINITY;
    for &(lo, hi) in parts {
        let mut out = 31u8;
        let mut least = f64::INFINITY;
        for c in corners((lo, hi)) {
            let d = c.as_dvec3() - eye;
            let (x, y, z) = (d.dot(right), d.dot(up), d.dot(fwd));
            out &= u8::from(z <= 0.0)
                | u8::from(x > z * tx) << 1
                | u8::from(-x > z * tx) << 2
                | u8::from(y > z * ty) << 3
                | u8::from(-y > z * ty) << 4;
            least = least.min(z);
        }
        if out != 0 {
            continue;
        }
        let frame = Frame { right, up, fwd, eye };
        let z = if least > 0.0 { least } else { nearest_in_frustum(&frame, lo.as_dvec3(), hi.as_dvec3(), tx, ty) };
        best = best.min(z);
        if best == 0.0 {
            break;
        }
    }
    if best.is_finite() {
        best as f32
    } else {
        f32::NAN
    }
}

struct Frame {
    right: DVec3,
    up: DVec3,
    fwd: DVec3,
    eye: DVec3,
}

/// The least depth of the part of a box inside the frustum, infinite for none: a three variable LP solved at the
/// vertices of the box's six faces and the frustum's four sides and eye plane, each n.v <= c in view coordinates.
/// Only boxes reaching behind the eye get here.
fn nearest_in_frustum(f: &Frame, lo: DVec3, hi: DVec3, tx: f64, ty: f64) -> f64 {
    let mut hs: Vec<[f64; 4]> = vec![
        [1.0, 0.0, -tx, 0.0],
        [-1.0, 0.0, -tx, 0.0],
        [0.0, 1.0, -ty, 0.0],
        [0.0, -1.0, -ty, 0.0],
        [0.0, 0.0, -1.0, 0.0],
    ];
    for k in 0..3 {
        let n = [f.right[k], f.up[k], f.fwd[k]];
        hs.push([n[0], n[1], n[2], hi[k] - f.eye[k]]);
        hs.push([-n[0], -n[1], -n[2], f.eye[k] - lo[k]]);
    }
    let eps = 1e-9 * 1f64.max(hi.distance(lo)).max(f.eye.length());
    let mut best = f64::INFINITY;
    let m = hs.len();
    for i in 0..m {
        for j in i + 1..m {
            for k in j + 1..m {
                let [a1, b1, c1, d1] = hs[i];
                let [a2, b2, c2, d2] = hs[j];
                let [a3, b3, c3, d3] = hs[k];
                let det = a1 * (b2 * c3 - b3 * c2) - b1 * (a2 * c3 - a3 * c2) + c1 * (a2 * b3 - a3 * b2);
                if det.abs() < 1e-12 {
                    continue;
                }
                let z = (a1 * (b2 * d3 - b3 * d2) - b1 * (a2 * d3 - a3 * d2) + d1 * (a2 * b3 - a3 * b2)) / det;
                if z >= best || z.is_nan() {
                    continue;
                }
                let x = (d1 * (b2 * c3 - b3 * c2) - b1 * (d2 * c3 - d3 * c2) + c1 * (d2 * b3 - d3 * b2)) / det;
                let y = (a1 * (d2 * c3 - d3 * c2) - d1 * (a2 * c3 - a3 * c2) + c1 * (a2 * d3 - a3 * d2)) / det;
                if hs.iter().all(|[a, b, c, d]| a * x + b * y + c * z <= d + eps) {
                    best = z;
                }
            }
        }
    }
    best.max(0.0)
}
