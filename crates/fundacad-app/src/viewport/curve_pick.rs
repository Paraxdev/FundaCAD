//! Picking the points of a 3D Curve: a click adds the point the pointer snaps to and one on a point drops it, while the
//! curve builds behind the pick. A Bridge Curve takes the end nearest the pointer of what is clicked.

use glam::{DVec3, Vec2, Vec3};
use gpui::{Context, Hsla, MouseButton, MouseMoveEvent, Pixels, Point, Window};
use serde_json::{json, Map, Value};

use super::canvas_open::marker_at;
use super::datums::geom::{self, Mark};
use super::gizmo::parts::PointKind;
use super::key_aim::stroke;
use super::point_pick::{dot, ring, vec2};
use super::Viewport;
use crate::i18n;
use crate::selection::Pick;
use crate::tools::{self, curve, edge_at, Spot, Target};

impl Viewport {
    /// The curve whose points the next clicks change.
    fn curve_picked(&self) -> Option<&Value> {
        let tool = self.tool.as_ref().filter(|t| t.arm == Some(curve::POINTS))?;
        tools::feature(self.doc()?, &tool.feature).filter(|f| curve::is(f))
    }

    pub fn curve_picking(&self) -> bool {
        self.curve_picked().is_some()
    }

    /// Where the points of `f` stand, by the build when it knows this many of them.
    fn curve_places(&self, f: &Value) -> Vec<DVec3> {
        let list = curve::points(f);
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        let built = geom::curve_points(result, f["id"].as_str().unwrap_or_default());
        if built.len() == list.len() {
            return built;
        }
        let params = self.doc().map(crate::sketch::solve::params).unwrap_or_default();
        let read = |p: &Value, k: &str| crate::sketch::field(p, k, &params).unwrap_or_default();
        list.iter().map(|p| DVec3::new(read(p, "x"), read(p, "y"), read(p, "z"))).collect()
    }

    /// The shown curve in space under `position`, as a pick names a path.
    pub(super) fn curve_under(&self, position: Point<Pixels>) -> Option<Pick> {
        self.curve_among(self.datum_marks(), position)
    }

    fn curve_among(&self, mut marks: Vec<Mark>, position: Point<Pixels>) -> Option<Pick> {
        let own = self.tool.as_ref().map(|t| t.feature.as_str());
        marks.retain(|m| matches!(m, Mark::Curve { .. }) && Some(m.id()) != own);
        let (cursor, size) = (self.local(position), self.view_size());
        let id = marker_at(&marks, 0.0, cursor, |p| self.win.camera.pixel(p, size))?;
        Some(Pick::Sketch { feature: id.to_string() })
    }

    /// The line of the curve in space `id`, None for any other step.
    pub(super) fn curve_line(&self, id: &str) -> Option<Vec<DVec3>> {
        geom::curve_line(&self.datums.mesh.as_ref()?.result, id)
    }

    /// The point of the curve a click at `position` drops.
    fn curve_point_under(&self, position: Point<Pixels>) -> Option<usize> {
        let cursor = vec2(position);
        let away = |p: &DVec3| Some(vec2(self.to_screen(p.as_vec3())?).distance(cursor));
        let places = self.curve_places(self.curve_picked()?);
        let near = places.iter().enumerate().filter_map(|(i, p)| Some((i, away(p)?)));
        near.filter(|(_, d)| *d <= super::placing::SNAP_PX).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    /// The bridge whose ends the next clicks set, and the armed one.
    fn bridge_picked(&self) -> Option<(&Value, Target)> {
        let tool = self.tool.as_ref()?;
        let arm = tool.arm.filter(|a| [curve::FROM, curve::TO].contains(a))?;
        Some((tools::feature(self.doc()?, &tool.feature).filter(|f| curve::is(f))?, arm))
    }

    pub fn bridge_picking(&self) -> bool {
        self.bridge_picked().is_some()
    }

    /// Both ends of `pick`, an edge or a curve in space, none of a closed one.
    fn ends_of(&self, pick: &Pick) -> Vec<(Value, Vec3)> {
        let (line, named): (Vec<Vec3>, Box<dyn Fn(&str, Vec3) -> Value>) = match pick {
            Pick::Edge { body, edge, .. } => {
                let lines = self.scene.body_index(body).and_then(|b| self.picking.lines().get(b));
                let line = lines.and_then(|l| l.get(*edge as usize)).cloned().unwrap_or_default();
                let edge = pick.selector().unwrap_or_default();
                (line, Box::new(move |end, at| edge_at(edge.clone(), end, at.to_array())))
            }
            Pick::Sketch { feature } => {
                let line = self.curve_line(feature).unwrap_or_default();
                let line = line.into_iter().map(|p| p.as_vec3()).collect();
                (line, Box::new(move |end, _| json!({"curve": feature, "end": end})))
            }
            _ => return Vec::new(),
        };
        match (line.first(), line.last()) {
            (Some(a), Some(b)) if a.distance(*b) > 1e-4 => vec![(named("start", *a), *a), (named("end", *b), *b)],
            _ => Vec::new(),
        }
    }

    /// The curve in space under `position` by the one line of it an end can name.
    fn bridge_curve_under(&self, position: Point<Pixels>) -> Option<Pick> {
        let mut marks = self.datum_marks();
        for m in &mut marks {
            if let Mark::Curve { id, lines } = m {
                *lines = self.curve_line(id).into_iter().collect();
            }
        }
        self.curve_among(marks, position)
    }

    /// The end a click at `position` joins.
    pub(super) fn bridge_end_under(&self, position: Point<Pixels>) -> Option<(Value, Vec3)> {
        let edge = || Some(self.picks_ranked(position, self.edge_reach()).1?.2);
        let pick = self.bridge_curve_under(position).or_else(edge);
        let mut ends = pick.map(|p| self.ends_of(&p)).unwrap_or_default();
        if ends.is_empty() {
            ends = self.sketch_ends(position);
        }
        let cursor = vec2(position);
        let away = |p: Vec3| Some(vec2(self.to_screen(p)?).distance(cursor));
        let near = ends.into_iter().filter_map(|(end, at)| Some((away(at)?, end, at)));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, end, at)| (end, at))
    }

    /// Where the end that is not armed stands.
    fn bridge_other(&self) -> Option<Vec3> {
        let (f, arm) = self.bridge_picked()?;
        let side = f.get(if arm == curve::FROM { curve::TO.field } else { curve::FROM.field })?;
        if let Some(id) = side.get("curve").and_then(Value::as_str) {
            let line = self.curve_line(id)?;
            return Some(if side["end"] == "end" { line.last() } else { line.first() }?.as_vec3());
        }
        if side.get("entity").is_some() {
            return self.sketch_place(side);
        }
        let at = side.get("point")?.as_array()?;
        let read = |i: usize| Some(at.get(i)?.as_f64()? as f32);
        Some(Vec3::new(read(0)?, read(1)?, read(2)?))
    }

    pub(super) fn bridge_take(&mut self, end: Option<(Value, Vec3)>, cx: &mut Context<Self>) {
        self.curve_live = None;
        let Some((end, _)) = end else { return self.say(i18n::t("tool.curve.noEnd"), cx) };
        if let Some(Err(why)) = self.run_edit(|r, d| r.pick(d, end.clone(), None), cx) {
            self.say(why, cx);
        }
    }

    /// Joins `pick`, named without a place on it, at its end nearest the other side.
    pub(super) fn bridge_row(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        let other = self.bridge_other().unwrap_or_default();
        let ends = self.ends_of(pick).into_iter();
        self.bridge_take(ends.min_by(|a, b| a.1.distance(other).total_cmp(&b.1.distance(other))), cx);
    }

    pub(super) fn curve_click(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(i) = self.curve_point_under(position) {
            return self.remove_target(i, cx);
        }
        match self.point_snap_kind(position) {
            Some((spot, _)) => self.curve_add(spot, cx),
            None => self.say(i18n::t("tool.curve.nothing"), cx),
        }
    }

    /// Adds a point with numbers to type beside the last one.
    pub fn curve_add_typed(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.curve_picked() else { return };
        self.curve_add(curve::typed_after(self.curve_places(f).last().copied()), cx);
    }

    fn curve_add(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.curve_live = None;
        if let Some(Err(why)) = self.run_edit(|r, d| curve::add(d, &r.feature, &spot), cx) {
            self.say(why, cx);
        }
    }

    pub(super) fn curve_hover(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let busy = self.nav.is_some() || e.pressed_button.is_some_and(|b| b != MouseButton::Left);
        let live = match self.curve_picking() && !busy && self.curve_point_under(e.position).is_none() {
            true => self.point_snap_kind(e.position),
            false if self.bridge_picking() && !busy => {
                self.bridge_end_under(e.position).map(|(end, at)| (Spot { at, by: Some(end) }, PointKind::Corner))
            }
            false => None,
        };
        self.curve_show(live, cx);
    }

    pub(super) fn curve_show(&mut self, live: Option<(Spot, PointKind)>, cx: &mut Context<Self>) {
        if self.curve_live != live {
            self.curve_live = live;
            cx.notify();
        }
    }

    pub(super) fn paint_curve(&self, [accent, hover, bg]: [Hsla; 3], window: &mut Window) {
        let places: Vec<Vec3> = match self.curve_picked() {
            Some(f) => self.curve_places(f).iter().map(|p| p.as_vec3()).collect(),
            None if self.bridge_picking() => self.bridge_other().into_iter().collect(),
            None => return,
        };
        let on = |p: Vec3| self.to_screen(p).map(vec2);
        let taken: Vec<Vec2> = places.into_iter().filter_map(on).collect();
        let live = self.curve_live.as_ref().and_then(|(s, kind)| Some((on(s.at)?, *kind != PointKind::Surface)));
        if let (Some(a), Some((b, _))) = (taken.last(), live) {
            stroke(window, &[*a, b], 3.5, bg.opacity(0.7));
            stroke(window, &[*a, b], 1.5, hover);
        }
        for p in &taken {
            dot(window, *p, 6.0, bg);
            dot(window, *p, 4.5, accent);
        }
        if let Some((p, snapped)) = live {
            if snapped {
                dot(window, p, 6.0, bg);
                dot(window, p, 4.5, hover);
                ring(window, p, 9.0, 1.5, hover);
            } else {
                ring(window, p, 5.0, 3.5, bg);
                ring(window, p, 5.0, 1.5, hover);
            }
        }
    }
}
