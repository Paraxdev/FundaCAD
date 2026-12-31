//! Where a running tool's value popup hangs, as FundaCAD 1's tools place their DimInput: by the model point the tool
//! acts on, offset so the box sits beside it and not over the handle.

#[cfg(test)]
#[path = "popup_spot_gizmo_tests.rs"]
mod gizmo_tests;
#[cfg(test)]
#[path = "popup_spot_tests.rs"]
mod tests;

use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, Context, EventEmitter, Pixels, Point};
use serde_json::Value;

use super::gizmo;
use super::scene::{Body, SceneBody};
use super::Viewport;
use crate::selection::Pick;
use crate::tools;

/// DimInput.position's cursor offset, the box's top left this far right of and below the point.
pub(crate) const CURSOR: f32 = 16.;

/// The world point a tool's popup is placed by and the screen offset of the box's top left from it, in px.
pub fn model_point(f: &Value, shown: &[Arc<Body>]) -> Option<(Vec3, [f32; 2])> {
    let ty = f.get("type").and_then(Value::as_str)?;
    let at = |v: &Value| {
        let a: Vec<f32> = v.as_array()?.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
        (a.len() == 3).then(|| Vec3::new(a[0], a[1], a[2]))
    };
    let first = |field: &str| {
        let v = f.get(field)?;
        let v = v.as_array().map_or(Some(v), |a| a.first())?;
        at(v.get("point")?)
    };
    match ty {
        // extrudeTool.ts positionDim: 28 px past the selection centre.
        "extrude" => {
            let points: Vec<Vec3> = f.get("regions")?.as_array()?.iter().filter_map(at).collect();
            let n = points.len().max(1) as f32;
            (!points.is_empty()).then(|| (points.iter().sum::<Vec3>() / n, [28., 28.]))
        }
        "press-pull" | "thread" | "textOnFace" | "emboss" => first("face").map(|p| (p, [CURSOR, CURSOR])),
        "shell" | "draft" | "offsetFace" | "thicken" => first("faces").map(|p| (p, [CURSOR, CURSOR])),
        "fillet" | "chamfer" => first("edges").map(|p| (p, [CURSOR, CURSOR])),
        // patternTool.ts: below and right of the gizmo, the arrows are the control.
        "patternLinear" | "patternCircular" => {
            let kind = gizmo::kind(f)?;
            let (lo, hi) = tools::sources_extent(f, shown)?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            let at = gizmo::anchor(kind, f, gizmo::pivot_of(kind, f, centre));
            Some((at, [24. + CURSOR, 84. + CURSOR]))
        }
        "patternPath" => {
            let (lo, hi) = tools::sources_extent(f, shown)?;
            Some(((Vec3::from(lo) + Vec3::from(hi)) * 0.5, [28., 28.]))
        }
        // moveTool.ts FIELDS_OFFSET_PX, right of the scale cubes so the fields never cover a handle.
        "move" | "duplicate" => {
            let kind = gizmo::kind(f)?;
            let (lo, hi) = tools::sources_extent(f, shown)?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            Some((gizmo::anchor(kind, f, gizmo::pivot_of(kind, f, centre)), [97. + CURSOR, CURSOR]))
        }
        // planeOffsetTool.ts: at the arrow's root, where the plane meets the middle of the bodies it cuts.
        "split" => {
            let (o, n) = gizmo::split_plane(f)?;
            let (lo, hi) = tools::sources_extent(&gizmo::split_sources(f), shown)?;
            let centre = (Vec3::from(lo) + Vec3::from(hi)) * 0.5;
            Some((centre - n * n.dot(centre - o), [CURSOR, CURSOR]))
        }
        // datumPoseTool.ts: beside the placed origin, past the rings' reach (DatumRings fieldsAt).
        "datumPlane" => {
            let (o, n) = gizmo::datum_frame(f)?;
            let offset = f.get("offset").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            Some((o + n * offset, [92. + CURSOR, CURSOR]))
        }
        _ => None,
    }
}

/// Where a tool whose targets keep no point hangs its popup: the middle of the body its first face names, else of the
/// shown bodies, so it is by the part and never at the world origin.
pub fn body_centre(f: &Value, shown: &[Arc<Body>]) -> Option<Vec3> {
    let named = ["face", "faces"].iter().find_map(|field| {
        let v = f.get(*field)?;
        let v = v.as_array().map_or(Some(v), |a| a.first())?;
        v.get("body").and_then(Value::as_str)
    });
    let bodies: Vec<&Body> = match named.and_then(|id| shown.iter().find(|b| b.id == id)) {
        Some(b) => vec![b],
        None => shown.iter().map(|b| &**b).collect(),
    };
    let mut points = bodies.iter().flat_map(|b| b.positions.chunks_exact(3)).map(Vec3::from_slice);
    let first = points.next()?;
    let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    Some((lo + hi) * 0.5)
}

/// A point on `face` and its normal: the middle of its largest triangle, which lies on the face also when the face
/// wraps around a hole.
pub fn face_centre(body: &SceneBody, face: u32) -> Option<(Vec3, Vec3)> {
    body.indices
        .chunks_exact(3)
        .filter(|t| body.vertices[t[0] as usize].face == face)
        .map(|t| {
            let [p, q, r] = [0, 1, 2].map(|k| body.vertices[t[k] as usize].position());
            ((q - p).cross(r - p).length(), (p + q + r) / 3., body.vertices[t[0] as usize].normal())
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at, n)| (at, n))
}

/// The popup's left edge: `dx` right of the model point, else as far to its left, so a gizmo near the view controls
/// keeps the box clear of both, else against `left` while it still ends short of the point, else pushed in against
/// `right`. Never left of `left`.
pub fn fit_x(anchor: f32, dx: f32, w: f32, left: f32, right: f32) -> f32 {
    let x = (anchor + dx).max(left);
    if x + w <= right {
        return x;
    }
    let flipped = (anchor - dx - w).min(right - w);
    if flipped >= left {
        flipped
    } else if left + w <= anchor {
        left
    } else {
        (right - w).max(left)
    }
}

/// The tools whose click on the view commits, as FundaCAD 1's "click to commit" and "click to apply", and the clean
/// click off the handles that ends moveTool.ts, planeOffsetTool.ts and datumPoseTool.ts.
const CLICK_COMMITS: [&str; 18] = [
    "extrude",
    "rib",
    "pipe",
    "thread",
    "press-pull",
    "shell",
    "draft",
    "offsetFace",
    "thicken",
    "patternLinear",
    "patternCircular",
    "patternPath",
    "split",
    "move",
    "duplicate",
    "datumPlane",
    "joint",
    "mechanism",
];

/// Whether a click commits a running `ty` tool, `on_model` when it lands on the part: a circular pattern keeps those
/// for its axis, FC1's "click an edge or face to turn about it". A click on nothing ends every tool, primitives and a
/// plugin's parts too, which have only the card's OK otherwise.
pub fn click_commits(ty: &str, on_model: bool) -> bool {
    !on_model || (CLICK_COMMITS.contains(&ty) && ty != "patternCircular")
}

/// Whether the click that commits `ty` still selects what it lands on, as moveTool.ts replays it through.
pub fn click_passes_through(ty: &str) -> bool {
    matches!(ty, "move" | "duplicate")
}

/// The bodies a running Move or Duplicate carries, which an additive click keeps selected as moveTool.ts does.
pub fn moving_picks(f: &Value) -> Vec<Pick> {
    if !click_passes_through(f.get("type").and_then(Value::as_str).unwrap_or_default()) {
        return Vec::new();
    }
    let ids = f.get("bodies").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    ids.map(|id| Pick::Body { body: id.into() }).collect()
}

/// Adds the `extra` picks not in `picks` yet, true when any was added.
pub fn merge_picks(picks: &mut Vec<Pick>, extra: Vec<Pick>) -> bool {
    let n = picks.len();
    for p in extra {
        if !picks.iter().any(|q| q.same(&p)) {
            picks.push(p);
        }
    }
    picks.len() != n
}

/// A click that commits the running popup tool, for the shell to enter what its fields hold first, as FundaCAD 1's
/// closeOpenEdit enters a typed value before the tool closes.
pub struct PopupCommit;

impl EventEmitter<PopupCommit> for Viewport {}

/// The running tool took a pick or gave one back, so what is typed next belongs in its value box again.
pub struct PopupPicked;

impl EventEmitter<PopupPicked> for Viewport {}

impl Viewport {
    /// Asks for the running popup tool's commit on a click that picks nothing for it, true when the click goes no
    /// further.
    pub(super) fn popup_click(&mut self, on_model: bool, cx: &mut Context<Self>) -> bool {
        let (Some(run), Some(doc)) = (self.running(), self.doc()) else { return false };
        let ty = tools::feature(doc, &run.feature).and_then(|f| f.get("type")).and_then(Value::as_str);
        let Some(ty) = ty.filter(|ty| run.missing(doc).is_none() && click_commits(ty, on_model)) else {
            return false;
        };
        let through = click_passes_through(ty);
        // As extrudeTool.ts commit, a followed depth of zero is ignored and the tool stays.
        let depth = tools::feature(doc, &run.feature).and_then(|f| f.get("distance")).and_then(Value::as_f64);
        if self.extrude_follow_key().is_some() && depth.is_some_and(|d| d.abs() < 1e-3) {
            return true;
        }
        cx.emit(PopupCommit);
        !through
    }

    /// The window point the running tool's popup puts its top left at, and the model point's window x, how far right
    /// of it the popup starts and the view's left, for the shell to flip it left when the view controls are in the way.
    pub fn popup_place(&self) -> Option<(Point<Pixels>, (f32, f32, f32))> {
        let (s, [dx, dy]) = self.popup_anchor()?;
        Some((point(s.x + px(dx), s.y + px(dy)), (s.x.as_f32(), dx, self.win.bounds.origin.x.as_f32())))
    }

    fn popup_anchor(&self) -> Option<(Point<Pixels>, [f32; 2])> {
        self.popup_root().or_else(|| {
            let f = tools::feature(self.doc()?, &self.running()?.feature)?;
            Some((self.to_screen(body_centre(f, &self.shown_bodies())?)?, [CURSOR, CURSOR]))
        })
    }

    /// The window point of what the running tool drags or measures from, and how far off it the popup starts.
    pub(super) fn popup_root(&self) -> Option<(Point<Pixels>, [f32; 2])> {
        let run = self.running()?;
        let f = tools::feature(self.doc()?, &run.feature)?;
        // dimInput.ts position: the blend's popup stands by its handle's root.
        if let Some(h) = self.blend_handle_frame() {
            return Some((self.to_screen(h.anchor)?, [CURSOR, CURSOR]));
        }
        let wall = gizmo::kind(f).filter(|k| matches!(k, gizmo::Kind::Rib | gizmo::Kind::Pipe));
        let root = |k| Some((k, self.gizmo.root(k, &run.feature, f).or_else(|| self.normal_frame(k, f))?));
        if let Some((kind, (o, n))) = wall.and_then(root) {
            let at = o + n * gizmo::along(kind, f, 0.0) as f32;
            return Some((self.to_screen(at)?, [28., 28.]));
        }
        if let Some(j) = self.joint_frame() {
            return Some((self.to_screen(j.at.as_vec3())?, [72. + CURSOR, CURSOR]));
        }
        if let Some(m) = &run.moved {
            let kind = gizmo::Kind::Move;
            let at = gizmo::anchor(kind, f, gizmo::pivot_of(kind, f, m.centre));
            return Some((self.to_screen(at)?, [97. + CURSOR, CURSOR]));
        }
        let (at, offset) = model_point(f, &self.shown_bodies())?;
        Some((self.to_screen(at)?, offset))
    }
}
