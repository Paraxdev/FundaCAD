//! The points a click names: ends, corners, centers and the sketch origin. The solver knows no origin, so a pick of it
//! becomes a construction point with a Fix once a dimension or constraint uses it, as FundaCAD 1's pinOriginPoint.

use fundacad_sketch::{Curve, Entity};
use glam::DVec2;
use serde_json::{json, Value};

use super::{dims, field, snap, Editor, Tool};
use crate::i18n::t;

/// A shape and the index of one of its points.
pub type PointRef = (String, i64);

/// The origin while no point stands on it yet.
pub const ORIGIN: &str = "__origin__";
const SAME_PLACE: f64 = 1e-3;
/// How far a finger's pick of a point reaches, against a pointer's.
pub const FINGER: f64 = 2.2;

/// What a click of the Dimension tool takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Shape(String),
    Point(PointRef),
}

struct Named {
    r: PointRef,
    at: DVec2,
    /// The part of the shape its point may cover, the rest stays the shape's own.
    room: f64,
    rank: u8,
}

fn room(e: &Entity, k: i64) -> f64 {
    match e {
        Entity::Line { x1, y1, x2, y2, .. } | Entity::Projected { curve: Curve::Line { x1, y1, x2, y2 }, .. } => {
            (x2 - x1).hypot(y2 - y1) / 3.0
        }
        Entity::Rectangle { width, height, .. } => width.min(*height) / 3.0,
        Entity::Ellipse { x, y, .. } => super::oval::Oval::of(e)
            .map(|o| o.quadrants())
            .into_iter()
            .flatten()
            .map(|q| q.distance(DVec2::new(*x, *y)) / 2.0)
            .fold(f64::INFINITY, f64::min),
        _ => match (e.as_round(), e.dim_ref_points().as_slice()) {
            (Some((_, r)), [(0, a), (1, b), ..]) if k < 2 => (a.x - b.x).hypot(a.y - b.y).max(r) / 3.0,
            (Some((_, r)), _) => r / 2.0,
            _ => f64::INFINITY,
        },
    }
}

/// The side `a` and `b` are the two ends of, a line or a rectangle's `~k`.
fn side(entities: &[Entity], a: &PointRef, b: &PointRef) -> Option<String> {
    let e = entities.iter().find(|e| a.0 == b.0 && a.1 != b.1 && e.id() == a.0)?;
    match e {
        Entity::Line { id, .. } => Some(id.clone()),
        Entity::Rectangle { id, .. } if (a.1 + 1) % 4 == b.1 => Some(format!("{id}~{}", a.1)),
        Entity::Rectangle { id, .. } if (b.1 + 1) % 4 == a.1 => Some(format!("{id}~{}", b.1)),
        _ => None,
    }
}

impl Editor {
    /// The fixed point an earlier pick of the origin left there.
    pub fn origin_point(&self) -> Option<String> {
        let o = snap::origin(&self.plane)?.p;
        self.entities.iter().filter(|e| e["type"] == "point").find_map(|e| {
            let at = DVec2::new(field(e, "x", &self.params)?, field(e, "y", &self.params)?);
            let id = e["id"].as_str().filter(|_| at.distance(o) < SAME_PLACE)?;
            self.constraints.iter().any(|c| c["type"] == "fix" && c["e"] == id).then(|| id.to_string())
        })
    }

    fn is_origin(&self, id: &str) -> bool {
        id == ORIGIN || self.origin_point().as_deref() == Some(id)
    }

    pub fn ref_pos(&self, (id, k): &PointRef) -> Option<DVec2> {
        if id == ORIGIN {
            return Some(snap::origin(&self.plane)?.p);
        }
        let q = self.solved_entity_of(id)?.ref_point(*k)?;
        Some(DVec2::new(q.x, q.y))
    }

    fn named_points(&self) -> Vec<Named> {
        let o = self.origin_point();
        let mut out = Vec::new();
        if let (None, Some(c)) = (&o, snap::origin(&self.plane)) {
            out.push(Named { r: (ORIGIN.into(), 0), at: c.p, room: f64::INFINITY, rank: 0 });
        }
        for e in self.solved.entities.iter().rev() {
            let rank = match e {
                Entity::Point { id, .. } => u8::from(o.as_ref() != Some(id)),
                _ => 2,
            };
            out.extend(e.dim_ref_points().into_iter().map(|(k, q)| Named {
                r: (e.id().to_string(), k),
                at: DVec2::new(q.x, q.y),
                room: room(e, k),
                rank,
            }));
        }
        out
    }

    /// The point nearest `p` within `tol`, a pointer's reach times `self.reach`. Of several at one place the origin
    /// goes first and those already `taken` last, so a second click there gets the next one. `whole` lets a point cover
    /// all of a short shape.
    fn ref_at(&self, p: DVec2, tol: f64, whole: bool, taken: &dyn Fn(&PointRef) -> bool) -> Option<PointRef> {
        let mut near: Vec<Named> = self.named_points();
        near.retain(|n| n.at.distance(p) <= tol);
        // The origin or a loose point leaves as much of a small shape around it as the shape's own point there does.
        let rooms: Vec<(DVec2, f64)> = near.iter().map(|n| (n.at, n.room)).collect();
        near.retain(|n| {
            let here = rooms.iter().filter(|r| r.0.distance(n.at) <= SAME_PLACE).map(|r| r.1);
            let room = if n.rank < 2 { here.fold(n.room, f64::min) } else { n.room };
            n.at.distance(p) <= if whole { room.max(tol / self.reach) } else { room }
        });
        let at = near.iter().min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)))?.at;
        near.retain(|n| n.at.distance(at) <= SAME_PLACE);
        near.into_iter().min_by_key(|n| (taken(&n.r), n.rank)).map(|n| n.r)
    }

    /// The point a click at `p` takes with the armed tool, None where it takes a shape or nothing. The cursor's mark
    /// follows it too, so what lights up is what a click gets.
    pub fn point_pick(&self, p: DVec2, tol: f64) -> Option<PointRef> {
        let held = |r: &PointRef| self.points.contains(r);
        let own = |r: &PointRef| self.points.iter().any(|q| q.0 == r.0);
        // A control point inside a curve shows only while the curve is selected, where it is picked as a pole.
        let shown = |r: &PointRef| r.1 < 2 || !matches!(self.solved_entity_of(&r.0), Some(Entity::Bspline { .. }));
        match self.tool {
            Tool::Select => self
                .ref_at(p, tol, false, &|r| self.sel_points.contains(r) || self.selected.contains(&r.0))
                .filter(|r| shown(r) && self.pole_at(p, tol).is_none()),
            Tool::Dimension if self.dim_round.is_none() => {
                self.ref_at(p, tol, false, &|r| held(r) || self.first.as_ref() == Some(&r.0)).filter(shown)
            }
            Tool::Constrain("fix") => self.point_at(p, tol, true),
            Tool::Constrain("horizontal" | "vertical") => {
                self.ref_at(p, tol, false, &own).filter(|r| shown(r) && !own(r))
            }
            Tool::Constrain("coincident") => self.ref_at(p, tol, true, &own),
            Tool::Constrain("midpoint") if self.points.is_empty() => self.ref_at(p, tol, true, &own),
            Tool::Constrain("symmetric") if self.points.len() < 2 => self.ref_at(p, tol, true, &own),
            _ => None,
        }
    }

    /// `point_pick` as a snap, so the cursor marks it as FundaCAD 1's snap marker does.
    pub fn pick_candidate(&self, p: DVec2, tol: f64) -> Option<snap::Snap> {
        let r = self.point_pick(p, tol)?;
        let origin = self.is_origin(&r.0);
        let center = match self.solved_entity_of(&r.0) {
            Some(Entity::Ellipse { .. }) => true,
            Some(e) => e.as_round().is_some() && (r.1 == 2 || e.dim_ref_points().len() == 1),
            None => origin,
        };
        Some(snap::Snap {
            p: self.ref_pos(&r)?,
            kind: if center { snap::Kind::Center } else { snap::Kind::Endpoint },
            r: Some(snap::Ref::Point { entity: r.0, at: r.1 }),
            guides: Vec::new(),
            label: origin.then_some(snap::Name::Origin),
        })
    }

    /// Whether the cursor's mark is on a point that a click selects or picks.
    pub fn marks_point(&self) -> bool {
        matches!(self.tool, Tool::Select | Tool::Dimension | Tool::Constrain(_))
            && self.drag.is_none()
            && self.cursor.as_ref().is_some_and(|c| c.r.is_some())
    }

    /// A new shape started on the point that stands for the origin is drawn on the origin.
    pub(super) fn snap_origin(&self, s: &mut snap::Snap) {
        if matches!(&s.r, Some(snap::Ref::Point { entity, .. }) if self.origin_point().as_ref() == Some(entity)) {
            (s.r, s.label) = (None, Some(snap::Name::Origin));
        }
    }

    /// Puts the point standing for the origin into `c` where it names the origin.
    pub(super) fn settle_origin(&mut self, c: &mut Value) {
        for k in ["e", "e1", "e2"] {
            if c[k] == ORIGIN {
                c[k] = json!(self.origin_point().unwrap_or_else(|| self.stand_on_origin()));
            }
        }
    }

    fn stand_on_origin(&mut self) -> String {
        let at = snap::origin(&self.plane).map_or(DVec2::ZERO, |c| c.p);
        let id = self.add_entity("point", json!({"type": "point", "x": at.x, "y": at.y, "construction": true}));
        self.constraints.push(json!({"type": "fix", "e": id, "p": 0}));
        if self.sel_points.iter().any(|r| r.0 == ORIGIN) {
            self.sel_points.retain(|r| r.0 != ORIGIN);
            self.selected.push(id.clone());
        }
        id
    }

    /// Whether `c` would put a fixed point on the origin, said so.
    pub(super) fn already_fixed(&mut self, c: &Value) -> bool {
        let end = |e: &str, p: &str| Some((c[e].as_str()?.to_string(), c[p].as_i64()?));
        let (Some(a), Some(b)) = (end("e1", "p1"), end("e2", "p2")) else { return false };
        let fixed = |r: &PointRef| {
            self.constraints.iter().any(|k| k["type"] == "fix" && k["e"] == r.0.as_str() && k["p"] == r.1)
        };
        let held =
            c["type"] == "coincident" && ((self.is_origin(&a.0) && fixed(&b)) || (self.is_origin(&b.0) && fixed(&a)));
        if held {
            self.notice = Some(t("sketch.mode.pointFixed"));
        }
        held
    }

    /// What the Dimension tool measures between the two ends of one side: the side.
    pub(super) fn side_of(&self, a: &Pick, b: &Pick) -> Option<Pick> {
        let (Pick::Point(a), Pick::Point(b)) = (a, b) else { return None };
        side(&self.solved.entities, a, b).map(Pick::Shape)
    }

    pub(super) fn pick_name(&self, pick: &Pick) -> String {
        match pick {
            Pick::Shape(id) | Pick::Point((id, _)) if self.is_origin(id) => t("sketch.snap.origin"),
            Pick::Shape(id) | Pick::Point((id, _)) => dims::line_name(&self.entities, id),
        }
    }

    /// Selects a point as a click on a shape selects the shape. A point entity is a shape.
    fn select_point(&mut self, r: PointRef, shift: bool) {
        if matches!(self.solved_entity_of(&r.0), Some(Entity::Point { .. })) {
            return self.select_click(Some(r.0), shift);
        }
        if !shift {
            self.select_click(None, false);
        } else if self.sel_points.contains(&r) {
            return self.sel_points.retain(|q| *q != r);
        }
        self.sel_points.push(r);
    }

    /// A Select click at `p`: the point there, else the shape.
    pub(super) fn select_at(&mut self, p: DVec2, tol: f64, shift: bool) {
        match self.point_pick(p, tol * self.reach) {
            Some(r) => self.select_point(r, shift),
            None => self.select_click(self.pick_at(p, tol), shift),
        }
    }

    /// Whether a click at `p` takes something.
    pub fn takes(&self, p: DVec2, tol: f64) -> bool {
        self.point_pick(p, tol * self.reach).is_some() || self.pick_at(p, tol * self.shape_reach()).is_some()
    }

    /// In Select a finger beside a shape turns the view, any other tool waits for a shape and reaches further for it.
    pub(super) fn shape_reach(&self) -> f64 {
        match self.tool {
            Tool::Dimension | Tool::Constrain(_) => self.reach,
            _ => 1.0,
        }
    }

    /// The selected and the pending points, for the view to mark.
    pub fn picked_points(&self) -> Vec<DVec2> {
        self.sel_points.iter().chain(&self.points).filter_map(|r| self.ref_pos(r)).collect()
    }

    pub(super) fn drop_lost_points(&mut self) {
        let kept = |e: &Self, r: &PointRef| e.ref_pos(r).is_some();
        let (sel, pts) = (std::mem::take(&mut self.sel_points), std::mem::take(&mut self.points));
        self.sel_points = sel.into_iter().filter(|r| kept(self, r)).collect();
        self.points = pts.into_iter().filter(|r| kept(self, r)).collect();
    }
}

#[cfg(test)]
#[path = "point_refs_tests.rs"]
mod tests;
