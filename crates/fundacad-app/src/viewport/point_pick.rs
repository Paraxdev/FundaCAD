//! FundaCAD 1's pickPointsInteractive: Plane Through Points, Datum Axis and Datum Point take points anywhere on the
//! model, snapped as the Move pivot is, and keep the edge, face or datum each one sits on.

#[cfg(test)]
#[path = "point_pick_tests.rs"]
pub(super) mod tests;

use fundacad_sketch::model::{Curve, Entity};
use glam::{Vec2, Vec3};
use gpui::{
    fill, point, px, size, Bounds, Context, EventEmitter, Hsla, MouseButton, MouseMoveEvent, Pixels, Point, Window,
};
use serde_json::{json, Value};

use super::datums::geom::Mark;
use super::gizmo::parts::PointKind;
use super::key_aim::stroke;
use super::scene::SceneBody;
use super::Viewport;
use crate::i18n;
use crate::selection::Pick;
use crate::tools::{edge_at, points_plane, Spot};

/// The last point of a pick was taken, for the shell to start the tool on them.
pub struct PointsPicked {
    pub tool: &'static str,
    pub spots: Vec<Spot>,
}

impl EventEmitter<PointsPicked> for Viewport {}

#[derive(Clone, Debug)]
pub(super) struct PointPick {
    tool: &'static str,
    need: usize,
    taken: Vec<Spot>,
    live: Option<(Spot, PointKind)>,
    down: Option<Point<Pixels>>,
}

/// Where a snap candidate came from.
enum Source {
    Edge(usize, usize, &'static str),
    Face(usize, u32, Vec3, Vec3),
    Datum(String),
    Sketch(String, String, i64),
    Bare,
}

/// Whether every corner of face `face` of `b` lies on one plane through `centre`.
fn level(b: &SceneBody, face: u32, centre: Vec3) -> bool {
    let on: Vec<Vec3> = b.vertices.iter().filter(|v| v.face == face).map(|v| v.position()).collect();
    let normal: Vec3 = b
        .indices
        .chunks_exact(3)
        .map(|t| [0, 1, 2].map(|k| &b.vertices[t[k] as usize]))
        .filter(|t| t[0].face == face)
        .map(|[p, q, r]| (q.position() - p.position()).cross(r.position() - p.position()))
        .sum();
    let normal = normal.normalize_or_zero();
    // Room for the rounding of f32 places, which grows with the distance from the origin.
    let slack = 1e-5 * on.iter().fold(0.0, |m: f32, p| m.max(p.abs().max_element()));
    normal != Vec3::ZERO && on.iter().all(|p| (*p - centre).dot(normal).abs() <= slack)
}

pub(super) fn vec2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

pub(super) fn dot(window: &mut Window, at: Vec2, r: f32, color: Hsla) {
    let bounds = Bounds::new(point(px(at.x - r), px(at.y - r)), size(px(r + r), px(r + r)));
    window.paint_quad(fill(bounds, color).corner_radii(px(r)));
}

pub(super) fn ring(window: &mut Window, at: Vec2, r: f32, width: f32, color: Hsla) {
    let pts: Vec<Vec2> = (0..=24).map(|i| at + Vec2::from_angle(i as f32 / 24.0 * std::f32::consts::TAU) * r).collect();
    stroke(window, &pts, width, color);
}

/// The point a click takes.
pub(super) fn mark(window: &mut Window, at: Vec2, color: Hsla) {
    dot(window, at, 4.5, color);
    ring(window, at, 9.0, 1.5, color);
}

impl Viewport {
    pub fn point_picking(&self) -> bool {
        self.point_pick.is_some()
    }

    /// Starts the pick of `need` points for `tool` with those `taken` already, replacing any running one.
    pub fn start_point_pick(
        &mut self,
        tool: &'static str,
        need: usize,
        taken: Vec<Spot>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.tool.is_some() {
            return Err(i18n::t("ctx.busy"));
        }
        if self.push.is_some() {
            return Err(i18n::t("viewport.pushing"));
        }
        self.blend_before_step(cx);
        self.finish_key_aim(cx);
        self.end_plane_pick();
        self.end_pick_run();
        self.light = None;
        self.hover = None;
        self.picking.hover_edge = None;
        self.picking.lit_spot = None;
        self.set_highlight(None, cx);
        self.point_pick = Some(PointPick { tool, need, taken, live: None, down: None });
        cx.notify();
        Ok(())
    }

    /// Esc drops the last point, or ends the pick when none is taken.
    pub(super) fn point_pick_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pick) = self.point_pick.as_mut() else { return false };
        if pick.taken.pop().is_none() {
            self.point_pick = None;
        }
        cx.notify();
        true
    }

    pub(super) fn point_pick_press(&mut self, position: Point<Pixels>) -> bool {
        let Some(pick) = self.point_pick.as_mut() else { return false };
        pick.down = Some(position);
        true
    }

    pub(super) fn point_pick_release(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(down) = self.point_pick.as_mut().and_then(|p| p.down.take()) else { return false };
        if !Self::dragged(down, position) {
            if let Some(spot) = self.point_snap(position) {
                self.take_spot(spot, cx);
            }
        }
        true
    }

    pub(super) fn point_pick_up_out(&mut self) {
        if let Some(pick) = self.point_pick.as_mut() {
            pick.down = None;
        }
    }

    /// False while the view is being turned or panned, so navigation keeps its own handling.
    pub(super) fn point_pick_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.point_pick.is_none() {
            return false;
        }
        let navigating = self.nav.is_some() || e.pressed_button.is_some_and(|b| b != MouseButton::Left);
        let live = if navigating { None } else { self.point_snap_kind(e.position) };
        self.point_pick_show(live, cx);
        !navigating
    }

    pub(super) fn point_pick_left(&mut self, cx: &mut Context<Self>) {
        self.point_pick_show(None, cx);
    }

    pub(super) fn point_pick_show(&mut self, live: Option<(Spot, PointKind)>, cx: &mut Context<Self>) {
        if let Some(pick) = self.point_pick.as_mut().filter(|p| p.live != live) {
            pick.live = live;
            cx.notify();
        }
    }

    pub(super) fn point_live(&self) -> Option<Vec3> {
        self.point_pick.as_ref()?.live.as_ref().map(|(s, _)| s.at)
    }

    /// Undo and redo may take away what the taken points sit on, so the pick starts over.
    pub(super) fn point_pick_stepped(&mut self) {
        if let Some(pick) = self.point_pick.as_mut() {
            pick.taken.clear();
            pick.live = None;
        }
    }

    pub fn take_spot(&mut self, spot: Spot, cx: &mut Context<Self>) {
        let Some(pick) = self.point_pick.as_ref() else { return };
        let why = if pick.taken.iter().any(|s| s.at.distance(spot.at) < 1e-4) {
            Some("tool.datum.need.differentSpots")
        } else if pick.need == 3 && pick.taken.len() == 2 {
            points_plane([pick.taken[0].at, pick.taken[1].at, spot.at])
                .is_none()
                .then_some("tool.datum.need.pointsInLine")
        } else {
            None
        };
        if let Some(why) = why {
            return self.say(i18n::t(why), cx);
        }
        let Some(pick) = self.point_pick.as_mut() else { return };
        pick.taken.push(spot);
        pick.live = None;
        if pick.taken.len() == pick.need {
            if let Some(done) = self.point_pick.take() {
                cx.emit(PointsPicked { tool: done.tool, spots: done.taken });
            }
        }
        cx.notify();
    }

    /// Whether the model stands clearly in front of `p` on its sight line.
    fn behind_model(&self, p: Vec3) -> bool {
        let Some(s) = self.to_screen(p) else { return true };
        let (o, d) = self.ray_at(s);
        let slack = 2.0 * self.win.camera.per_pixel(self.win.bounds.size.height.as_f32());
        self.pick_ray(o, d).is_some_and(|h| (h.point - o).dot(d) < (p - o).dot(d) - slack)
    }

    /// The points a sketch curve can be named by, as the engine counts them.
    fn sketch_spots(&self) -> Vec<(Vec3, Source)> {
        let Some(doc) = self.doc() else { return Vec::new() };
        let editors = crate::sketch::areas::shown_editors(doc, false, None);
        editors
            .flat_map(|e| {
                let named = |x: &Entity| match x {
                    Entity::Bspline { closed: true, .. } | Entity::Projected { curve: Curve::Poly(_), .. } => 0,
                    Entity::Bspline { .. } => 2,
                    _ => i64::MAX,
                };
                let spots = e.solved.entities.iter().flat_map(|x| {
                    let points = x.dim_ref_points().into_iter().filter(|(k, _)| *k < named(x));
                    points.map(|(k, q)| (x.id().to_string(), k, e.plane.to_3d(glam::DVec2::new(q.x, q.y)).as_vec3()))
                });
                spots.map(|(id, k, at)| (at, Source::Sketch(e.feature.clone(), id, k))).collect::<Vec<_>>()
            })
            .collect()
    }

    /// The two ends of the sketch curve under `position` as a bridge names them, none of a closed one.
    pub(super) fn sketch_ends(&self, position: Point<Pixels>) -> Vec<(Value, Vec3)> {
        let Some(doc) = self.doc() else { return Vec::new() };
        let shown: Vec<_> = crate::sketch::areas::shown_editors(doc, false, None).collect();
        let (o, d) = self.ray_at(position);
        let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let Some((sketch, entity)) = crate::sketch::project::curve_at(&shown, o, d, tol) else { return Vec::new() };
        let on = self.sketch_spots().into_iter().filter_map(|(at, source)| match source {
            Source::Sketch(s, e, p) if s == sketch && e == entity => Some((p, at)),
            _ => None,
        });
        let on: Vec<(i64, Vec3)> = on.collect();
        // A circle has its middle alone, a rectangle four corners.
        if !on.iter().any(|(p, _)| *p == 1) || on.iter().any(|(p, _)| *p > 2) {
            return Vec::new();
        }
        let named = |(p, at)| (json!({"sketch": sketch, "entity": entity, "p": p}), at);
        on.into_iter().filter(|(p, _)| *p < 2).map(named).collect()
    }

    /// Where the sketch point `named` stands.
    pub(super) fn sketch_place(&self, named: &Value) -> Option<Vec3> {
        self.sketch_spots().into_iter().find_map(|(at, source)| match source {
            Source::Sketch(s, e, p) => {
                (named["sketch"] == json!(s) && named["entity"] == json!(e) && named["p"] == json!(p)).then_some(at)
            }
            _ => None,
        })
    }

    pub(super) fn point_snap(&self, position: Point<Pixels>) -> Option<Spot> {
        self.point_snap_kind(position).map(|(spot, _)| spot)
    }

    /// pointSnap.ts: a corner, edge middle, datum point or a flat face's centre near the cursor, else the surface
    /// under it. A curve takes the points of sketches too.
    pub(super) fn point_snap_kind(&self, position: Point<Pixels>) -> Option<(Spot, PointKind)> {
        let cursor = vec2(position);
        let to = self.projector();
        let near = |p: Vec3| {
            let away = vec2(to(p)?).distance(cursor);
            (away <= super::placing::SNAP_PX && !self.clipped(p)).then_some(away)
        };
        let mut found: Vec<(PointKind, f32, Vec3, Source)> = Vec::new();
        for (bi, lines) in self.picking.lines().iter().enumerate() {
            for (ei, line) in lines.iter().enumerate() {
                let (Some(a), Some(b)) = (line.first(), line.last()) else { continue };
                let mid = super::edges::midpoint(line).filter(|_| line.len() >= 2);
                let ends = [(Some(*a), PointKind::Corner, "start"), (Some(*b), PointKind::Corner, "end")];
                for (p, kind, end) in ends.into_iter().chain([(mid, PointKind::Middle, "mid")]) {
                    if let Some((p, away)) = p.and_then(|p| Some((p, near(p)?))) {
                        found.push((kind, away, p, Source::Edge(bi, ei, end)));
                    }
                }
            }
        }
        for m in self.datum_marks() {
            if let Mark::Point { id, at } = m {
                let p = at.as_vec3();
                if let Some(away) = near(p) {
                    found.push((PointKind::Corner, away, p, Source::Datum(id)));
                }
            }
        }
        if self.curve_picking() {
            for (p, source) in self.sketch_spots() {
                if let Some(away) = near(p) {
                    found.push((PointKind::Corner, away, p, source));
                }
            }
        }
        let (o, d) = self.ray_at(position);
        if let Some(h) = self.pick_ray(o, d) {
            let body = self.scene.bodies.get(h.body);
            let centre = body.and_then(|b| Some((b, super::gizmo::face_centre(b, h.face)?)));
            let centre = centre.and_then(|(b, c)| Some((b, c, near(c)?)));
            // A curved face's centre lies off the face, a cylinder's on its axis.
            if let Some((_, c, away)) = centre.filter(|(b, c, _)| level(b, h.face, *c)) {
                found.push((PointKind::Centre, away, c, Source::Face(h.body, h.face, h.point, h.normal)));
            }
            found.push((PointKind::Surface, 0.0, h.point, Source::Bare));
        }
        // Ranked as pick_point does, and the sight test is a ray cast, so it stops at the first point in sight.
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        // A face's centre may lie under what stands on the face, so it is not held to the sight test.
        let (kind, _, at, source) =
            found.into_iter().find(|(kind, _, p, _)| *kind <= PointKind::Centre || !self.behind_model(*p))?;
        let by = match source {
            Source::Edge(bi, ei, end) => {
                self.edge_pick(bi, ei).and_then(|p| p.selector()).map(|edge| edge_at(edge, end, at.to_array()))
            }
            Source::Face(bi, face, on, normal) => {
                let body = self.scene.bodies.get(bi)?.source.id.clone();
                let pick = Pick::Face { body, face, point: on.to_array(), normal: normal.to_array() };
                pick.selector().map(|face| json!({ "face": face }))
            }
            Source::Datum(id) => Some(json!({ "datum": id })),
            Source::Sketch(sketch, entity, p) => Some(json!({ "sketch": sketch, "entity": entity, "p": p })),
            Source::Bare => None,
        };
        Some((Spot { at, by }, kind))
    }

    pub(super) fn point_pick_prompt(&self) -> Option<String> {
        let pick = self.point_pick.as_ref()?;
        let key = match pick.need {
            3 => "tool.datum.threePoints",
            2 => "tool.datum.axisPoints",
            _ => "tool.datum.point",
        };
        let prompt = i18n::t(key);
        Some(i18n::tr!("tool.datum.pointsTaken", prompt = prompt, taken = pick.taken.len(), n = pick.need))
    }

    pub(super) fn paint_point_pick(&self, [accent, hover, bg]: [Hsla; 3], window: &mut Window) {
        let Some(pick) = &self.point_pick else { return };
        let on = |s: &Spot| self.to_screen(s.at).map(vec2);
        let taken: Vec<Vec2> = pick.taken.iter().filter_map(on).collect();
        let live = pick.live.as_ref().and_then(|(s, kind)| Some((on(s)?, *kind != PointKind::Surface)));
        let line = |window: &mut Window, a: Vec2, b: Vec2, color: Hsla| {
            stroke(window, &[a, b], 3.5, bg.opacity(0.7));
            stroke(window, &[a, b], 1.5, color);
        };
        for w in taken.windows(2) {
            line(window, w[0], w[1], accent);
        }
        if let (Some(a), Some((b, _))) = (taken.last(), live) {
            line(window, *a, b, hover);
        }
        if pick.need == 3 && taken.len() + usize::from(live.is_some()) >= 3 {
            let last = live.map_or(taken[taken.len() - 1], |l| l.0);
            line(window, last, taken[0], if live.is_some() { hover } else { accent });
        }
        for p in &taken {
            dot(window, *p, 6.0, bg);
            dot(window, *p, 4.5, accent);
        }
        if let Some((p, snapped)) = live {
            if snapped {
                dot(window, p, 6.0, bg);
                mark(window, p, hover);
            } else {
                ring(window, p, 5.0, 3.5, bg);
                ring(window, p, 5.0, 1.5, hover);
            }
        }
    }
}
