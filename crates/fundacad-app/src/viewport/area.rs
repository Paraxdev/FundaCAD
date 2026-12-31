//! Box selection in screen space, as FundaCAD 1's areaSelect: a rightward drag is a window (wholly inside), a leftward
//! one a crossing (touched at all). A point behind the eye is never in the box, so a box takes less than it might,
//! never more.

#[cfg(test)]
#[path = "box_select_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui::{point, px, quad, size, BorderStyle, Bounds, Context, Hsla, KeyDownEvent, Pixels, Point, Window};

use super::edges;
use super::scene::SceneBody;
use super::Viewport;
use crate::i18n::tr;
use crate::selection::{Filter, Mods, Pick};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Window,
    Crossing,
}

/// What a box takes: `All` follows the pick filter, the others take only their kind. Tab cycles them in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Takes {
    #[default]
    All,
    Faces,
    Edges,
    Bodies,
}

impl Takes {
    pub fn next(self) -> Takes {
        match self {
            Takes::All => Takes::Faces,
            Takes::Faces => Takes::Edges,
            Takes::Edges => Takes::Bodies,
            Takes::Bodies => Takes::All,
        }
    }

    /// The word FundaCAD 1's prompt selects on.
    pub fn id(self) -> &'static str {
        match self {
            Takes::All => "all",
            Takes::Faces => "faces",
            Takes::Edges => "edges",
            Takes::Bodies => "bodies",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

/// The rectangle between two corners and its mode, read off the horizontal direction only. Exactly vertical is a
/// window, the stricter of the two.
pub fn drag_box(a: Vec2, b: Vec2) -> (Rect, Mode) {
    let mode = if b.x < a.x { Mode::Crossing } else { Mode::Window };
    (Rect { min: a.min(b), max: a.max(b) }, mode)
}

pub fn point_in(p: Vec2, r: &Rect) -> bool {
    p.is_finite() && p.cmpge(r.min).all() && p.cmple(r.max).all()
}

pub fn all_inside(pts: &[Vec2], r: &Rect) -> bool {
    !pts.is_empty() && pts.iter().all(|p| point_in(*p, r))
}

fn spans_overlap(pts: &[Vec2], axis: Vec2, r: &Rect) -> bool {
    let span = |it: &mut dyn Iterator<Item = Vec2>| {
        it.map(|p| p.dot(axis)).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)))
    };
    let (lo, hi) = span(&mut pts.iter().copied());
    let corners = [r.min, Vec2::new(r.max.x, r.min.y), r.max, Vec2::new(r.min.x, r.max.y)];
    let (rlo, rhi) = span(&mut corners.into_iter());
    !(hi < rlo || rhi < lo)
}

/// Separating axes over the rectangle's axes and the shape's edge normals, so it is exact: a small box inside one huge
/// triangle is a hit. Two points are a segment.
pub fn convex_touches(pts: &[Vec2], r: &Rect) -> bool {
    match pts.len() {
        0 => return false,
        _ if pts.iter().any(|p| !p.is_finite()) => return false,
        1 => return point_in(pts[0], r),
        _ => {}
    }
    if !spans_overlap(pts, Vec2::X, r) || !spans_overlap(pts, Vec2::Y, r) {
        return false;
    }
    let n = pts.len();
    for i in 0..n {
        let d = pts[(i + 1) % n] - pts[i];
        if d == Vec2::ZERO {
            continue;
        }
        if !spans_overlap(pts, Vec2::new(-d.y, d.x), r) {
            return false;
        }
        if n == 2 {
            break;
        }
    }
    true
}

/// A window needs every sample inside, a crossing tests each segment, so an edge passing through counts.
pub fn polyline_in(pts: &[Vec2], r: &Rect, mode: Mode) -> bool {
    match (mode, pts.len()) {
        (_, 0) => false,
        (Mode::Window, _) => all_inside(pts, r),
        (Mode::Crossing, 1) => point_in(pts[0], r),
        (Mode::Crossing, _) => pts.windows(2).any(|s| convex_touches(s, r)),
    }
}

pub fn triangle_in(tri: &[Vec2; 3], r: &Rect, mode: Mode) -> bool {
    match mode {
        Mode::Window => all_inside(tri, r),
        Mode::Crossing => convex_touches(tri, r),
    }
}

/// A window needs every triangle inside, a crossing any. No triangles is never a hit: they all faced away.
pub fn face_in(tris: &[[Vec2; 3]], r: &Rect, mode: Mode) -> bool {
    match mode {
        Mode::Window => !tris.is_empty() && tris.iter().all(|t| triangle_in(t, r, mode)),
        Mode::Crossing => tris.iter().any(|t| triangle_in(t, r, mode)),
    }
}

/// The screen extent of some points, None when one is behind the eye.
pub type Extent = Option<(Vec2, Vec2)>;

pub fn extent(pts: &[Vec2]) -> Extent {
    if pts.is_empty() || pts.iter().any(|p| !p.is_finite()) {
        return None;
    }
    Some(pts.iter().fold((pts[0], pts[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
}

/// Whether the extent settles it at once: Some for taken or not, None when only the shape itself can say.
pub fn quick(e: Extent, r: &Rect, mode: Mode) -> Option<bool> {
    match (mode, e) {
        (Mode::Window, e) => Some(e.is_some_and(|(lo, hi)| lo.cmpge(r.min).all() && hi.cmple(r.max).all())),
        (Mode::Crossing, Some((lo, hi))) if lo.x > r.max.x || hi.x < r.min.x || lo.y > r.max.y || hi.y < r.min.y => {
            Some(false)
        }
        (Mode::Crossing, _) => None,
    }
}

pub struct FaceShot {
    pub face: u32,
    pub tris: Vec<[Vec2; 3]>,
    pub extent: Extent,
    /// The middle of its largest triangle and the normal there, where a pick of it points.
    pub spot: (Vec3, Vec3),
    area: f32,
}

pub struct BodyShot {
    pub faces: Vec<FaceShot>,
    /// None when no face faces the eye, or part of one is behind it.
    pub extent: Extent,
}

/// The model on screen for a box, taken once per drag.
#[derive(Default)]
pub struct Shot {
    pub bodies: Vec<BodyShot>,
    /// Per body, per edge, its screen polyline, None when part of it is behind the eye.
    pub edges: Vec<Vec<Option<Vec<Vec2>>>>,
}

/// Faces turned away from the eye, by their normals, are left out unless `see_through`, edges never are: a silhouette edge belongs to the face
/// turned away as much as to the one turned to you. `kept` drops what a Section cuts away.
pub fn shoot(
    bodies: &[SceneBody],
    lines: &[super::edges::Lines],
    project: impl Fn(Vec3) -> Option<Vec2>,
    facing: impl Fn(Vec3, Vec3) -> bool,
    kept: impl Fn(Vec3) -> bool,
    see_through: bool,
) -> Shot {
    let nan = Vec2::splat(f32::NAN);
    let mut shot = Shot::default();
    for body in bodies {
        let screen: Vec<Vec2> = body.vertices.iter().map(|v| project(v.position()).unwrap_or(nan)).collect();
        let mut faces: Vec<FaceShot> = Vec::new();
        let mut slot: std::collections::HashMap<u32, usize> = Default::default();
        for tri in body.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| &body.vertices[i as usize]);
            let n = a.normal() + b.normal() + c.normal();
            let face = a.face;
            let [a, b, c] = [a, b, c].map(|v| v.position());
            if (!see_through && !facing(a, n)) || !kept((a + b + c) / 3.0) {
                continue;
            }
            let t = [tri[0], tri[1], tri[2]].map(|i| screen[i as usize]);
            let i = *slot.entry(face).or_insert_with(|| {
                faces.push(FaceShot { face, tris: Vec::new(), extent: None, spot: (a, n), area: -1.0 });
                faces.len() - 1
            });
            let f = &mut faces[i];
            f.tris.push(t);
            let area = (b - a).cross(c - a).length();
            if area > f.area {
                f.area = area;
                f.spot = ((a + b + c) / 3.0, n.normalize_or_zero());
            }
        }
        let mut all: Option<Vec<Vec2>> = Some(Vec::new());
        for f in &mut faces {
            let pts: Vec<Vec2> = f.tris.iter().flatten().copied().collect();
            f.extent = extent(&pts);
            match (f.extent, &mut all) {
                (Some((lo, hi)), Some(all)) => all.extend([lo, hi]),
                _ => all = None,
            }
        }
        let extent = all.and_then(|a| extent(&a));
        shot.bodies.push(BodyShot { faces, extent });
    }
    shot.edges = lines
        .iter()
        .map(|body| {
            body.iter()
                .map(|line| {
                    let kept_pts: Vec<Vec3> = line.iter().copied().filter(|p| kept(*p)).collect();
                    let pts: Option<Vec<Vec2>> = kept_pts.iter().map(|p| project(*p)).collect();
                    pts.filter(|p| !p.is_empty())
                })
                .collect()
        })
        .collect();
    shot
}

/// What a box covers, by scene body: faces, edges and whole bodies. A window takes a body only when all of it is
/// inside, a crossing as soon as one face is touched.
#[derive(Debug, Default, PartialEq)]
pub struct Got {
    pub faces: Vec<(usize, u32)>,
    pub edges: Vec<(usize, usize)>,
    pub bodies: Vec<usize>,
}

pub fn collect(shot: &Shot, r: &Rect, mode: Mode) -> Got {
    let mut got = Got::default();
    for (bi, body) in shot.bodies.iter().enumerate() {
        let mut touched = false;
        for f in &body.faces {
            if quick(f.extent, r, mode).unwrap_or_else(|| face_in(&f.tris, r, mode)) {
                got.faces.push((bi, f.face));
                touched = true;
            }
        }
        let whole = match mode {
            Mode::Window => quick(body.extent, r, mode) == Some(true),
            Mode::Crossing => touched,
        };
        if whole {
            got.bodies.push(bi);
        }
    }
    for (bi, lines) in shot.edges.iter().enumerate() {
        for (ei, line) in lines.iter().enumerate() {
            let Some(pts) = line else { continue };
            if quick(extent(pts), r, mode).unwrap_or_else(|| polyline_in(pts, r, mode)) {
                got.edges.push((bi, ei));
            }
        }
    }
    got
}

/// A box being dragged with the left button, in view pixels.
pub struct Drag {
    from: Vec2,
    at: Vec2,
    additive: bool,
    takes: Takes,
    shot: Shot,
    /// The camera and view size the shot was taken with.
    seen: (Mat4, Vec2),
    /// The selection the box would leave, shown while it is dragged and kept on release.
    pub preview: Vec<Pick>,
}

impl Drag {
    fn rect(&self) -> (Rect, Mode) {
        drag_box(self.from, self.at)
    }
}

impl Viewport {
    /// FundaCAD 1's canAreaSelect: not while a tool, a sketch, a target pick or a drag owns the screen.
    pub(super) fn area_allowed(&self) -> bool {
        self.session.is_some()
            && self.tool.is_none()
            && self.sketch.is_none()
            && !self.sketch_ui.picking
            && self.push.is_none()
            && self.blend.is_none()
            && self.arm().is_none()
            && !self.inspect_takes_click()
            && !self.stress_takes_click()
            && self.exploded().is_none()
    }

    fn area_shot(&self) -> Shot {
        let eye = self.win.camera.eye();
        let look = (self.win.camera.target - eye).normalize_or_zero();
        let ortho = super::display::projection().ortho_for(&self.win.camera);
        let facing = |p: Vec3, n: Vec3| n.dot(if ortho { look } else { p - eye }) < 0.0;
        shoot(
            &self.scene.bodies,
            self.picking.lines(),
            self.screen(),
            facing,
            |p| !self.clipped(p),
            self.win.display.xray,
        )
    }

    /// A build landing mid drag replaces the scene the box was taken of, so it is taken again.
    pub(super) fn area_rescan(&mut self) {
        if self.picking.area.is_some() {
            let (shot, seen) = (self.area_shot(), self.screen_camera());
            if let Some(d) = &mut self.picking.area {
                (d.shot, d.seen) = (shot, seen);
            }
            self.area_collect();
        }
    }

    pub(super) fn area_begin(&mut self, from: Point<Pixels>, mods: Mods) {
        let shot = self.area_shot();
        let local = from - self.win.bounds.origin;
        let from = Vec2::new(local.x.as_f32(), local.y.as_f32());
        let additive = mods.shift;
        let preview = if additive { self.picking.selection.picks.clone() } else { Vec::new() };
        let seen = self.screen_camera();
        self.picking.area = Some(Drag { from, at: from, additive, takes: Takes::All, shot, seen, preview });
    }

    pub(super) fn area_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let local = at - self.win.bounds.origin;
        if let Some(d) = &mut self.picking.area {
            d.at = Vec2::new(local.x.as_f32(), local.y.as_f32());
        }
        self.area_update(cx);
    }

    fn area_update(&mut self, cx: &mut Context<Self>) {
        if !self.area_follow_view() {
            self.area_collect();
        }
        cx.notify();
    }

    /// Takes the box again when the view moved or changed its size under it.
    fn area_follow_view(&mut self) -> bool {
        let moved = self.picking.area.as_ref().is_some_and(|d| d.seen != self.screen_camera());
        if moved {
            self.area_rescan();
        }
        moved
    }

    fn area_collect(&mut self) {
        let Some(d) = &self.picking.area else { return };
        let (r, mode) = d.rect();
        let got = collect(&d.shot, &r, mode);
        let bodies = match d.takes {
            Takes::All => match self.picking.filter {
                Filter::Faces => false,
                Filter::Bodies => true,
                Filter::Auto => self.picking.selection.picks.iter().any(|p| matches!(p, Pick::Body { .. })),
            },
            Takes::Bodies => true,
            Takes::Faces | Takes::Edges => false,
        };
        let mut picks = if d.additive { self.picking.selection.picks.clone() } else { Vec::new() };
        let mut add = |p: Pick| {
            if !picks.iter().any(|q| q.same(&p)) {
                picks.push(p);
            }
        };
        let id = |bi: usize| self.scene.bodies.get(bi).map(|b| b.source.id.clone());
        if bodies {
            got.bodies.iter().filter_map(|bi| id(*bi)).for_each(|body| add(Pick::Body { body }));
        } else {
            if d.takes != Takes::Edges {
                for (bi, face) in &got.faces {
                    let shot = d.shot.bodies.get(*bi).and_then(|b| b.faces.iter().find(|f| f.face == *face));
                    let (Some(body), Some(f)) = (id(*bi), shot) else { continue };
                    let (point, normal) = (f.spot.0.to_array(), f.spot.1.to_array());
                    add(Pick::Face { body, face: *face, point, normal });
                }
            }
            if d.takes != Takes::Faces {
                for (bi, ei) in &got.edges {
                    let line = self.picking.lines().get(*bi).and_then(|l| l.get(*ei));
                    let (Some(body), Some(line)) = (id(*bi), line) else { continue };
                    let Some(mid) = edges::midpoint(line) else { continue };
                    let dir = edges::straight(line).map(|d| d.to_array());
                    add(Pick::Edge { body, edge: *ei as u32, mid: mid.to_array(), dir });
                }
            }
        }
        if let Some(d) = &mut self.picking.area {
            d.preview = picks;
        }
    }

    /// Drops an open box, leaving the selection as it was. False with none open.
    pub(super) fn area_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.picking.area.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// The release keeps what the box showed, as one selection change.
    pub(super) fn area_end(&mut self, cx: &mut Context<Self>) {
        self.area_follow_view();
        if let Some(d) = self.picking.area.take() {
            self.set_selection(d.preview, cx);
            cx.notify();
        }
    }

    /// Tab while a box is open cycles what it takes, FundaCAD 1's area filter.
    pub(super) fn area_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if e.keystroke.key != "tab" || !self.area_tab(cx) {
            return false;
        }
        cx.stop_propagation();
        true
    }

    pub fn area_open(&self) -> bool {
        self.picking.area.is_some()
    }

    /// Steps an open box to what it takes next, false with no box open. The shell calls it before dispatch, as a
    /// focused panel field would otherwise walk focus on Tab.
    pub fn area_tab(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(d) = &mut self.picking.area else { return false };
        d.takes = d.takes.next();
        self.area_update(cx);
        true
    }

    /// The picks the view shows as selected: the box's while one is dragged.
    pub(super) fn shown_picks(&self) -> &[Pick] {
        self.picking.area.as_ref().map_or(&self.picking.selection.picks, |d| &d.preview)
    }

    pub(super) fn area_status(&self) -> Option<String> {
        let d = self.picking.area.as_ref()?;
        let key = match d.rect().1 {
            Mode::Window => "areaSelect.window",
            Mode::Crossing => "areaSelect.crossing",
        };
        Some(tr!(key, takes = d.takes.id()))
    }

    /// The rubber band, solid for a window and dashed for a crossing, one pixel at any zoom.
    pub(super) fn paint_area(&self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let Some(d) = &self.picking.area else { return };
        paint_box(d.rect(), bounds.origin, color, window);
    }
}

pub(super) fn paint_box((r, mode): (Rect, Mode), at: Point<Pixels>, color: Hsla, window: &mut Window) {
    let (fill, style) = match mode {
        Mode::Window => (0.1, BorderStyle::Solid),
        Mode::Crossing => (0.06, BorderStyle::Dashed),
    };
    let origin = at + point(px(r.min.x), px(r.min.y));
    let size = size(px(r.max.x - r.min.x), px(r.max.y - r.min.y));
    window.paint_quad(quad(Bounds { origin, size }, px(0.), color.opacity(fill), px(1.), color, style));
}
