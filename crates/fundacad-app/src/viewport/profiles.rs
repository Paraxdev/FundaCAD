//! Finished sketches in the view: the ones shown in Items, and every one while a tool picks their areas, with the area
//! under the cursor and the ones the running feature holds lit.

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;

use std::collections::HashMap;

use glam::DVec2;
use gpui::*;
use serde_json::{json, Map, Value};

use super::renderer::DatumVertex;

use super::Viewport;
use crate::selection::{Pick, PickKind};
use crate::sketch::areas::{self, Area, Ink, Shown};
use crate::sketch::fill;
use crate::tools;
use crate::tools::Target;

/// FC1's overlay.ts sketchFreeColor, sketchFillColor, constructionColor, projectedColor and projectedStaleColor.
const LINE: u32 = 0x5b9bff;
const FILL: u32 = 0x3a7bd5;
const CONSTRUCTION: u32 = 0xffa64d;
const PROJECTED: u32 = 0xb07fe8;
const STALE: u32 = 0xd9a24d;
/// Construction dashes as the open sketch draws them, projected ones as overlay.ts PROJECTED_DASH_PX and _GAP_PX.
const CONSTRUCTION_DASH: [f32; 2] = [5.0, 4.0];
const PROJECTED_DASH: [f32; 2] = [14.0, 3.0];
/// overlay.ts pointMarker: a cross 0.9 mm each way and a 9 px dot.
const MARK_MM: f64 = 0.9;
const MARK_DOT: f32 = 9.0;
const LINE_PX: f32 = 1.5;

#[derive(Default)]
pub struct Profiles {
    key: Option<(u64, u64, Option<String>, Option<String>)>,
    pub(super) shown: Vec<Shown>,
    /// The area under the cursor, as its sketch and stored point.
    pub(super) hover: Option<(String, [f64; 3])>,
    /// The area Tab lit for the running feature, as the feature, its sketch and stored point.
    pub(super) lit: Option<(String, String, [f64; 3])>,
    /// A press on the picked areas' arrow, handed to the Extrude arrow once the tool runs.
    grab: Option<Point<Pixels>>,
    /// Bumped by each build, so the model's cut lines under a sketch are asked again.
    built: u64,
    /// Per sketch, the build its cut lines were asked at, and the lines in sketch mm once the engine answered.
    cuts: HashMap<String, (u64, Option<Vec<Vec<DVec2>>>)>,
    /// Sketches with a question out, so a burst of builds asks once and the answer's lateness asks again.
    asking: std::collections::HashSet<String>,
}

/// A press on the picked areas' arrow, the shell starts Extrude on them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProfileExtrude;

impl EventEmitter<ProfileExtrude> for Viewport {}

/// Whether a held entry of `field` names `area`: a region point of the feature's sketch, a loft profile, or a sweep's
/// sketch id.
fn names(area: &Area, entry: &Value, feature: Option<&Value>) -> bool {
    let point = |v: &Value| -> Option<[f64; 3]> {
        let a = v.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    match entry {
        Value::String(s) => match feature.filter(|f| f["type"] == "sweep").and_then(|f| f.get("region")) {
            Some(v) => point(v).is_some_and(|p| area.holds(s, p)),
            None => *s == area.sketch,
        },
        Value::Object(o) => {
            let (k, p) = (o.get("sketch").and_then(Value::as_str), o.get("region").and_then(point));
            k.zip(p).is_some_and(|(k, p)| area.holds(k, p))
        }
        v => feature.and_then(|f| f["sketch"].as_str()).zip(point(v)).is_some_and(|(k, p)| area.holds(k, p)),
    }
}

/// The plane normal and points the areas' arrow stands on: the picked areas, or the one closed area of a sketch picked
/// by its line.
fn handle_areas(picks: &[Pick], shown: &[Shown]) -> Option<(glam::DVec3, Vec<[f64; 3]>)> {
    if picks.iter().any(|p| matches!(p, Pick::Edge { .. })) {
        return None;
    }
    let areas: Vec<(&str, [f64; 3])> = picks
        .iter()
        .filter_map(|p| match p {
            Pick::Area { sketch, point } => Some((sketch.as_str(), *point)),
            _ => None,
        })
        .collect();
    if !areas.is_empty() {
        let plane_of = |&(k, p): &(&str, [f64; 3])| shown.iter().find(|s| s.areas.iter().any(|a| a.holds(k, p)));
        let planes: Vec<_> = areas.iter().map(|a| plane_of(a).map(|s| s.plane)).collect::<Option<_>>()?;
        let first = planes[0];
        let same = |q: &crate::sketch::plane::Plane| {
            q.n.dot(first.n) > 1.0 - 1e-9 && (q.origin - first.origin).dot(first.n).abs() < 1e-6
        };
        if !planes.iter().all(same) {
            return None;
        }
        return Some((first.n, areas.into_iter().map(|(_, q)| q).collect()));
    }
    let [Pick::Sketch { feature }] = picks else { return None };
    match &shown.iter().find(|s| &s.sketch == feature)?.areas[..] {
        [one] => Some((one.plane.n, vec![one.point])),
        _ => None,
    }
}

impl Viewport {
    /// FC1's region nudge: the arrow on the picked sketch areas while nothing runs, at their mean point along the
    /// first one's plane normal. Picked edges take the handle first.
    pub(super) fn area_handle(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        if self.tool.is_some() || self.sketch.is_some() || self.push.is_some() || self.blend.is_some() {
            return None;
        }
        let (n, points) = handle_areas(&self.picking.selection.picks, &self.profiles.shown)?;
        let sum = points.iter().fold(glam::DVec3::ZERO, |m, q| m + glam::DVec3::from(*q));
        Some(((sum / points.len() as f64).as_vec3(), n.as_vec3()))
    }

    pub(super) fn area_on_knob(&self, position: Point<Pixels>) -> bool {
        let at = self.local(position);
        self.area_handle().and_then(|(a, n)| self.handle_reach(a, n, at)).is_some_and(|r| r <= 0.0)
    }

    /// A press on the areas' arrow starts Extrude, and a drag from it goes on into the depth.
    pub(super) fn area_knob_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if !self.area_on_knob(position) {
            return false;
        }
        self.profiles.grab = Some(position);
        cx.emit(ProfileExtrude);
        true
    }

    /// The first move after the arrow was pressed hands the press to the running Extrude's arrow.
    pub(super) fn area_grab_resume(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(at) = self.profiles.grab.take() else { return };
        if e.pressed_button == Some(MouseButton::Left) && self.tool.is_some() {
            self.gizmo_press(at, &Modifiers::default(), cx);
        }
    }
    fn picking_areas(&self) -> bool {
        self.arm().is_some_and(|a| a.kind == PickKind::Area)
    }

    pub(super) fn refresh_profiles(&mut self) {
        // As FC1's sketchVisibility, a tool picking areas sees only the shown sketches, consumed ones stay hidden.
        let open = self.sketch.as_ref().map(|e| e.feature.clone());
        // As FC1's forcedSketchId, the sketch a running tool builds from shows though building from it hid it.
        let forced = self.tool.as_ref().zip(self.doc()).and_then(|(t, d)| {
            let f = tools::feature(d, &t.feature)?;
            let field = if f["type"] == "sweep" { "profile" } else { "sketch" };
            f.get(field)?.as_str().map(String::from)
        });
        let key = Some((self.win.changes, self.win.opened, open.clone(), forced.clone()));
        if self.profiles.key == key {
            return;
        }
        self.profiles.key = key;
        let cuts: HashMap<String, Vec<Vec<DVec2>>> =
            self.profiles.cuts.iter().filter_map(|(id, (_, c))| Some((id.clone(), c.clone()?))).collect();
        self.profiles.shown = self
            .doc()
            .map(|d| {
                let mut shown = areas::shown_cut(d, false, open.as_deref(), &cuts);
                if let Some(f) = forced.filter(|f| !shown.iter().any(|s| s.sketch == *f)) {
                    shown.extend(
                        areas::shown_cut(d, true, open.as_deref(), &cuts).into_iter().filter(|s| s.sketch == f),
                    );
                }
                shown
            })
            .unwrap_or_default();
    }

    /// A build landed: the model under each sketch may have moved.
    pub(super) fn profiles_built(&mut self, cx: &mut Context<Self>) {
        self.profiles.built += 1;
        self.ask_profile_cuts(cx);
    }

    /// FC1's profileCutCache: asks the engine where the model under each shown sketch ends, so a sketch on a face
    /// offers the part of a shape on the face and its overhang as separate areas, as the feature builds them.
    pub(super) fn ask_profile_cuts(&mut self, cx: &mut Context<Self>) {
        self.refresh_profiles();
        let Some(session) = self.session.as_ref() else { return };
        let (built, opened) = (self.profiles.built, self.win.opened);
        for s in &self.profiles.shown {
            if self.profiles.asking.contains(&s.sketch)
                || self.profiles.cuts.get(&s.sketch).is_some_and(|(at, _)| *at == built)
            {
                continue;
            }
            let pts: Vec<DVec2> = s.lines.iter().flat_map(|(l, _)| l.iter().copied()).collect();
            let Some((lo, hi)) = pts.iter().fold(None, |b: Option<(DVec2, DVec2)>, p| {
                Some(b.map_or((*p, *p), |(lo, hi)| (lo.min(*p), hi.max(*p))))
            }) else {
                continue;
            };
            let reach: Vec<Value> = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]
                .into_iter()
                .map(|p| json!(s.plane.to_3d(p).to_array()))
                .collect();
            let mut fields = Map::new();
            fields
                .insert("document".into(), Value::Object(crate::sketch::project::prefix_doc(&session.doc, &s.sketch)));
            fields.insert("origin".into(), json!(s.plane.origin.to_array()));
            fields.insert("normal".into(), json!(s.plane.n.to_array()));
            fields.insert("reach".into(), Value::Array(reach));
            let (client, sketch, plane) = (session.client.clone(), s.sketch.clone(), s.plane);
            // The last lines stay until the answer, so the areas do not flicker whole and back.
            let had = self.profiles.cuts.remove(&sketch).and_then(|(_, c)| c);
            self.profiles.cuts.insert(sketch.clone(), (built, had));
            self.profiles.asking.insert(sketch.clone());
            cx.spawn(async move |this, cx| {
                let answer = cx.background_spawn(async move { client.request("profileCuts", fields) }).await;
                // Not ready means no build in the engine holds this model yet, the next build asks again.
                let Some(cuts) = answer.ok().and_then(|m| m.get("cuts")?.as_array().cloned()) else {
                    Self::while_open(&this, opened, cx, |v, _| v.profiles.asking.remove(&sketch));
                    return;
                };
                let lines: Vec<Vec<DVec2>> = cuts
                    .iter()
                    .filter_map(|l| {
                        l.as_array()?
                            .iter()
                            .map(|p| {
                                let p = p.as_array()?;
                                let w =
                                    glam::DVec3::new(p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?);
                                Some(plane.to_2d(w))
                            })
                            .collect()
                    })
                    .collect();
                Self::while_open(&this, opened, cx, |v, cx| {
                    v.profiles.asking.remove(&sketch);
                    if v.profiles.built == built {
                        v.profiles.cuts.insert(sketch, (built, Some(lines)));
                        v.profiles.key = None;
                        cx.notify();
                    } else {
                        v.ask_profile_cuts(cx);
                    }
                });
            })
            .detach();
        }
    }

    fn area_at(&mut self, position: Point<Pixels>) -> Option<&Area> {
        self.refresh_profiles();
        let (o, d) = self.ray_at(position);
        areas::under(self.profiles.shown.iter().flat_map(|s| &s.areas), o, d)
    }

    pub(super) fn area_pick(&mut self, position: Point<Pixels>) -> Option<Pick> {
        self.area_at(position).map(|a| Pick::Area { sketch: a.sketch.clone(), point: a.point })
    }

    /// The shown sketch whose curve is under `position`, as a sweep's path is clicked.
    pub(super) fn sketch_curve_pick(&self, position: Point<Pixels>) -> Option<Pick> {
        let shown: Vec<_> = areas::shown_editors(self.doc()?, false, None).collect();
        let (o, d) = self.ray_at(position);
        let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let (feature, _) = crate::sketch::project::curve_at(&shown, o, d, tol)?;
        Some(Pick::Sketch { feature })
    }

    /// FC1's regionAt outside a tool: a shown sketch's area, unless a body stands in front of it.
    pub(super) fn free_area_at(&mut self, position: Point<Pixels>) -> Option<Pick> {
        if self.tool.is_some() || self.sketching() {
            return None;
        }
        self.area_over_model(position)
    }

    /// The shown sketch area at `position` unless a body stands in front of it, whatever runs.
    pub(super) fn area_over_model(&mut self, position: Point<Pixels>) -> Option<Pick> {
        let (o, d) = self.ray_at(position);
        let area = self.area_at(position)?;
        let at = area.plane.hit(o, d).map(|q| (area.plane.to_3d(q) - o.as_dvec3()).length())?;
        let (pick, size) = (Pick::Area { sketch: area.sketch.clone(), point: area.point }, area_of(area));
        let surface = self.pick_ray(o, d).map(|h| ((h.point - o).length() as f64, face_area(&self.scene, h)));
        let model = self.scene.bounds().map_or(0.0, |(_, r)| 2.0 * r as f64);
        region_beats_surface(at, surface, model, size).then_some(pick)
    }

    pub(super) fn hover_area_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.ask_profile_cuts(cx);
        let took = match self.picking_areas() {
            true => self.area_at(position).map(|a| (a.sketch.clone(), a.point)),
            false => match self.free_area_at(position) {
                Some(Pick::Area { sketch, point }) => Some((sketch, point)),
                _ => None,
            },
        };
        if took != self.profiles.hover {
            self.profiles.hover = took;
            cx.notify();
        }
    }

    /// The running extrude's area field, which a plain profile click leaves for the depth.
    pub(super) fn extrude_regions(&self) -> Option<Target> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        let extrude = tools::feature(doc, &tool.feature)?.get("type").and_then(Value::as_str) == Some("extrude");
        tool.need.iter().copied().find(|t| extrude && t.kind == PickKind::Area && t.field == "regions")
    }

    /// extrudeTool.ts's Ctrl-click at depth: adds or drops an area, and goes back to picking once none is left.
    pub(super) fn regather_area(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.extrude_regions().filter(|_| self.arm().is_none()) else { return false };
        let Some(pick) = self.area_pick(position) else { return false };
        let held = self.follow_held();
        self.set_arm(Some(t), cx);
        self.pick_target(pick, false, cx);
        if self.holds_targets() {
            self.set_arm(None, cx);
            self.set_follow_held(held);
        }
        true
    }

    /// Whether the held `entry` of the running feature is the area `pick` landed in, so the click drops it.
    pub(super) fn holds_area(&self, feature: &str, entry: &Value, pick: &Pick) -> bool {
        let Pick::Area { sketch, point } = pick else { return false };
        let own = self.doc().and_then(|d| tools::feature(d, feature));
        let area = self.profiles.shown.iter().flat_map(|s| &s.areas).find(|a| a.holds(sketch, *point));
        area.is_some_and(|a| names(a, entry, own))
    }

    /// The areas the running feature holds in its area fields.
    pub(super) fn held_areas(&self) -> Vec<&Area> {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return Vec::new() };
        let own = tools::feature(doc, &tool.feature);
        let held: Vec<Value> = tool
            .need
            .iter()
            .filter(|t| t.kind == PickKind::Area)
            .flat_map(|t| tools::entries(doc, &tool.feature, t.field))
            .collect();
        self.profiles.shown.iter().flat_map(|s| &s.areas).filter(|a| held.iter().any(|e| names(a, e, own))).collect()
    }

    /// The shown sketches as triangles for the renderer, which tests them against the model's depth as overlay.ts
    /// does, so a body in front hides them.
    pub(super) fn profile_triangles(&mut self, accent: u32) -> Vec<DatumVertex> {
        use super::datums::draw;
        let mut out = Vec::new();
        if !self.win.display.shows(super::display::OverlayKind::Sketches) {
            return out;
        }
        self.refresh_profiles();
        if self.profiles.shown.is_empty() {
            return out;
        }
        let view = draw::View::new(&self.win.camera, self.win.bounds.size.height.as_f32());
        let held = self.held_areas();
        let chosen: Vec<(&str, [f64; 3])> = self
            .picking
            .selection
            .picks
            .iter()
            .filter_map(|p| match p {
                Pick::Area { sketch, point } => Some((sketch.as_str(), *point)),
                _ => None,
            })
            .collect();
        for s in &self.profiles.shown {
            let at = |q: DVec2| s.plane.to_3d(q).as_vec3();
            for a in &s.areas {
                let lit = held.iter().any(|h| std::ptr::eq(*h, a)) || chosen.iter().any(|(k, p)| a.holds(k, *p));
                let hot = self.profiles.hover.as_ref().is_some_and(|(k, p)| a.holds(k, *p));
                let (hex, alpha) = area_fill(lit, hot, accent);
                let color = draw::linear(hex, alpha);
                for t in fill::triangulate(&a.outline, &a.holes) {
                    let [p, q, r] = t.map(|v| a.plane.to_3d(v).as_vec3());
                    out.extend([p, q, r].map(|v| DatumVertex { position: v.into(), color }));
                }
            }
            for (l, ink) in &s.lines {
                let (hex, dash) = ink_style(*ink);
                let pts: Vec<_> = l.iter().map(|q| at(*q)).collect();
                draw::path(&mut out, &view, &pts, LINE_PX, dash, draw::linear(hex, 1.0));
            }
            for (q, ink) in &s.marks {
                let color = draw::linear(ink_style(*ink).0, 1.0);
                let (dx, dy) = (DVec2::X * MARK_MM, DVec2::Y * MARK_MM);
                draw::line(&mut out, &view, at(*q - dx), at(*q + dx), LINE_PX, color);
                draw::line(&mut out, &view, at(*q - dy), at(*q + dy), LINE_PX, color);
                draw::disc(&mut out, &view, at(*q), MARK_DOT / 2.0, color);
            }
        }
        out
    }
}

/// The colour and dash overlay.ts curveObjects gives an entity of a finished sketch.
fn ink_style(ink: Ink) -> (u32, Option<[f32; 2]>) {
    match ink {
        Ink::Plain => (LINE, None),
        Ink::Construction => (CONSTRUCTION, Some(CONSTRUCTION_DASH)),
        Ink::Projected => (PROJECTED, Some(PROJECTED_DASH)),
        Ink::Stale => (STALE, Some(PROJECTED_DASH)),
    }
}

/// FC1's FILL_MAT, FILL_HOVER_MAT and FILL_SELECTED_MAT: every closed area of a shown sketch is shaded, a chosen one
/// in the accent as sketchSelectColor.
fn area_fill(lit: bool, hot: bool, accent: u32) -> (u32, f32) {
    match (lit, hot) {
        (true, _) => (accent, 0.34),
        (_, true) => (FILL, 0.34),
        _ => (FILL, 0.18),
    }
}

/// The area of `a` with its holes taken out.
pub(super) fn area_of(a: &Area) -> f64 {
    let ring = |r: &[DVec2]| (0..r.len()).map(|i| r[i].perp_dot(r[(i + 1) % r.len()])).sum::<f64>().abs() / 2.0;
    ring(&a.outline) - a.holes.iter().map(|h| ring(h)).sum::<f64>()
}

/// The area of the face `hit` lies on, from its body's triangles.
fn face_area(scene: &super::scene::Scene, hit: super::pick::Hit) -> f64 {
    let body = &scene.bodies[hit.body];
    body.indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| &body.vertices[i as usize]))
        .filter(|[a, ..]| a.face == hit.face)
        .map(|[a, b, c]| (b.position() - a.position()).cross(c.position() - a.position()).length() as f64 / 2.0)
        .sum()
}

/// FC1's regionBeatsSurface: a body nearer than the sketch plane by more than a hair of the model's size takes the
/// click, and at a tie so does a face whose area the profile matches within 2%, as a profile tracing a whole face is
/// that face to the user. `surface` is the body hit's distance and its face's area.
fn region_beats_surface(region: f64, surface: Option<(f64, f64)>, model: f64, region_area: f64) -> bool {
    let Some((surface, face)) = surface.filter(|(s, _)| s.is_finite()) else { return true };
    let scale = if model.is_finite() && model > 0.0 { model } else { 0.0 };
    let tol = (scale * 0.002).max(1e-6);
    if surface < region - tol {
        return false;
    }
    if surface > region + tol || !(face > 0.0) {
        return true;
    }
    (region_area - face).abs() > face * 0.02
}
