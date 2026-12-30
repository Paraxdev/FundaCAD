//! Loose ends of a sketch profile, FundaCAD 1's sketch/looseEnds.ts: ends meeting nothing (open, red) and ends
//! meeting a curve only by position with no constraint holding them (untied, amber). The dots and Tie Loose Ends
//! both read it.

use std::collections::{HashMap, HashSet};

use fundacad_sketch::geom::coinc_key;
use fundacad_sketch::{Curve, Entity};
use glam::DVec2;
use serde_json::{json, Value};

use crate::i18n::{t, tr};

/// Above this many ends the scan is skipped, a huge import would stall the sketcher.
pub const CAP: usize = 20000;
/// Open ends this close, relative to the profile and at most 10 mm, are a gap rather than a sketch meant to stay open.
const GAP_FRACTION: f64 = 0.1;
const GAP_MAX_MM: f64 = 10.0;
/// Ends this close close an area, as `coinc_key` joins them.
const CLOSES_MM: f64 = 1e-3;

#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub entity: String,
    pub p: i64,
    pub at: DVec2,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    End { entity: String, p: i64 },
    Curve { entity: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Untied {
    pub end: End,
    pub touches: Touch,
    pub gap: f64,
    pub tieable: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LooseEnds {
    pub open: Vec<End>,
    pub untied: Vec<Untied>,
    pub capped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapKind {
    None,
    Tieable,
    /// Every open end has a mate within the gap reach, so tying at `reach` closes it.
    Gap,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GapReport {
    pub kind: GapKind,
    pub open: usize,
    pub tieable: usize,
    pub gap_mm: f64,
    pub reach: f64,
}

fn profile<'a>(solved: &'a [Entity], construction: &dyn Fn(&str) -> bool) -> Vec<&'a Entity> {
    solved
        .iter()
        .filter(|e| !matches!(e, Entity::Point { .. } | Entity::Other { .. }) && !construction(e.id()))
        .collect()
}

/// The ends a user can tie: open curves only, projected geometry is fixed and never moves.
fn movable_ends(e: &Entity) -> &'static [i64] {
    match e {
        Entity::Line { .. } | Entity::Arc { .. } => &[0, 1],
        Entity::Spline { points, .. } if points.len() > 1 => &[0, 1],
        Entity::Bspline { poles, closed: false, .. } if poles.len() > 1 => &[0, 1],
        _ => &[],
    }
}

/// Points another end can land on: movable ends, rectangle corners, projected curve ends.
fn target_ends(e: &Entity) -> &'static [i64] {
    match e {
        Entity::Rectangle { .. } => &[0, 1, 2, 3],
        Entity::Projected { curve: Curve::Line { .. } | Curve::Arc { .. }, .. } => &[0, 1],
        Entity::Projected { curve: Curve::Poly(pts), .. } => match (pts.first(), pts.last()) {
            (Some(a), Some(b)) if a.x != b.x || a.y != b.y => &[0, 1],
            _ => &[],
        },
        _ => movable_ends(e),
    }
}

/// A pointOnCurve target the solver understands.
fn curve_tieable(e: &Entity) -> bool {
    match e {
        Entity::Line { .. } | Entity::Circle { .. } | Entity::Arc { .. } => true,
        Entity::Projected { curve, .. } => !matches!(curve, Curve::Poly(_)),
        _ => false,
    }
}

/// A curve may close onto itself only when it is free form, a line or arc would collapse.
fn self_closable(e: &Entity) -> bool {
    matches!(e, Entity::Spline { .. } | Entity::Bspline { .. })
}

/// The curve as drawn: closed outlines end where they start.
pub fn polyline(x: &Entity) -> Option<Vec<DVec2>> {
    super::regions::outline(x)
        .map(|mut o| {
            o.push(o[0]);
            o
        })
        .or_else(|| super::regions::path(x))
        .or_else(|| match x {
            Entity::Spline { .. } | Entity::Bspline { .. } => super::curves::pick_path(x),
            _ => None,
        })
}

fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let l2 = d.length_squared();
    let t = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + d * t)
}

struct Path<'a> {
    e: &'a Entity,
    pts: Vec<DVec2>,
    min: DVec2,
    max: DVec2,
}

fn curve_dist(c: &Path, p: DVec2) -> f64 {
    match c.e {
        Entity::Line { x1, y1, x2, y2, .. } => seg_dist(p, DVec2::new(*x1, *y1), DVec2::new(*x2, *y2)),
        Entity::Circle { x, y, radius: r, .. } | Entity::Projected { curve: Curve::Circle { x, y, r }, .. } => {
            (p.distance(DVec2::new(*x, *y)) - r).abs()
        }
        Entity::Ellipse { .. } => super::oval::Oval::of(c.e).map_or(f64::INFINITY, |o| o.gap(p)),
        _ => c.pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::INFINITY, f64::min),
    }
}

/// Whether `p` lies on the curve, a sampled one within the sag its chords leave as `arrange::Group::curved` has it.
fn meets(c: &Path, p: DVec2) -> bool {
    if p.cmplt(c.min - CLOSES_MM).any() || p.cmpgt(c.max + CLOSES_MM).any() {
        return false;
    }
    if !matches!(c.e, Entity::Arc { .. } | Entity::Spline { .. } | Entity::Bspline { .. }) {
        return curve_dist(c, p) <= CLOSES_MM;
    }
    let near = c.pts.windows(2).map(|w| (seg_dist(p, w[0], w[1]), w)).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((d, w)) = near else { return false };
    if d <= CLOSES_MM {
        return true;
    }
    let past_end = c.pts.first().into_iter().chain(c.pts.last()).any(|q| q.distance(p) <= d + 1e-9);
    !past_end
        && match c.e {
            Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
                super::draw::circle3(DVec2::new(*x1, *y1), DVec2::new(*mx, *my), DVec2::new(*x2, *y2))
                    .is_some_and(|(o, r)| (p.distance(o) - r).abs() <= CLOSES_MM)
            }
            _ => d <= 0.02 * w[0].distance(w[1]),
        }
}

type Key = (String, i64);

#[derive(Default)]
struct Joins(HashMap<Key, Key>);

impl Joins {
    fn of(constraints: &[Value]) -> Self {
        let mut j = Joins::default();
        for c in constraints.iter().filter(|c| c["type"] == "coincident") {
            j.union(key(&c["e1"], &c["p1"]), key(&c["e2"], &c["p2"]));
        }
        j
    }

    fn find(&mut self, k: &Key) -> Key {
        let mut r = k.clone();
        while let Some(up) = self.0.get(&r).filter(|up| **up != r) {
            r = up.clone();
        }
        self.0.insert(k.clone(), r.clone());
        r
    }

    fn union(&mut self, a: Key, b: Key) -> bool {
        let (ra, rb) = (self.find(&a), self.find(&b));
        if ra == rb {
            return false;
        }
        self.0.insert(ra, rb);
        true
    }
}

fn key(e: &Value, p: &Value) -> Key {
    (e.as_str().unwrap_or_default().to_string(), p.as_f64().unwrap_or(0.0) as i64)
}

/// Coincidents join into classes, so a chain through a construction end still ties the ends on it. An end is tied
/// when its class holds another profile end, or a pointOnCurve or midpoint puts it on a profile curve.
fn tied_ends(profile: &[&Entity], constraints: &[Value]) -> Vec<Key> {
    let mut joins = Joins::of(constraints);
    let mut members: HashMap<Key, Vec<Key>> = HashMap::new();
    for e in profile {
        for &p in target_ends(e) {
            let k = (e.id().to_string(), p);
            members.entry(joins.find(&k)).or_default().push(k);
        }
    }
    let mut on_curve: HashMap<Key, Vec<String>> = HashMap::new();
    for c in constraints {
        let curve = match c["type"].as_str() {
            Some("pointOnCurve") => &c["curve"],
            Some("midpoint") => &c["line"],
            _ => continue,
        };
        let Some(curve) = curve.as_str().filter(|id| profile.iter().any(|e| e.id() == *id)) else { continue };
        let r = joins.find(&key(&c["e"], &c["p"]));
        on_curve.entry(r).or_default().push(curve.to_string());
    }
    let mut tied = Vec::new();
    for e in profile {
        for &p in movable_ends(e) {
            let r = joins.find(&(e.id().to_string(), p));
            let mates = members.get(&r).map(Vec::as_slice).unwrap_or_default();
            let held = mates.iter().any(|(id, q)| if id == e.id() { *q != p && self_closable(e) } else { true })
                || on_curve.get(&r).is_some_and(|cs| cs.iter().any(|c| c != e.id()));
            if held {
                tied.push((e.id().to_string(), p));
            }
        }
    }
    tied
}

fn paths<'a>(profile: &[&'a Entity]) -> Vec<Path<'a>> {
    profile
        .iter()
        .map(|e| {
            let pts = polyline(e).unwrap_or_default();
            let min = pts.iter().fold(DVec2::INFINITY, |m, p| m.min(*p));
            let max = pts.iter().fold(DVec2::NEG_INFINITY, |m, p| m.max(*p));
            Path { e, pts, min, max }
        })
        .collect()
}

/// The ends of `own` curves that meet nothing among `all`, the pattern copies included, nor a polygon's or slot's
/// outline, whatever the zoom and the constraints.
pub fn unmet_ends(own: &[Entity], all: &[Entity], construction: &HashSet<String>, polygons: &[Vec<DVec2>]) -> Vec<End> {
    let drawn = |id: &str| construction.contains(id);
    let mut ends: Vec<End> = Vec::new();
    for e in profile(own, &drawn) {
        ends.extend(movable_ends(e).iter().filter_map(|&p| {
            let q = e.ref_point(p)?;
            Some(End { entity: e.id().to_string(), p, at: DVec2::new(q.x, q.y) })
        }));
    }
    if ends.len() > CAP {
        return Vec::new();
    }
    let all = profile(all, &drawn);
    let mut at: HashMap<(i64, i64), usize> = HashMap::new();
    for q in all.iter().flat_map(|e| target_ends(e).iter().filter_map(|&p| e.ref_point(p))) {
        *at.entry(coinc_key(q.x, q.y)).or_default() += 1;
    }
    ends.retain(|e| at.get(&coinc_key(e.at.x, e.at.y)).is_none_or(|n| *n < 2));
    if ends.is_empty() {
        return ends;
    }
    let mut by_x: Vec<usize> = (0..ends.len()).collect();
    by_x.sort_by(|&i, &j| ends[i].at.x.total_cmp(&ends[j].at.x));
    let mut met = vec![false; ends.len()];
    let mut meet = |min: f64, max: f64, on: &dyn Fn(&End) -> bool| {
        let from = by_x.partition_point(|&i| ends[i].at.x < min - CLOSES_MM);
        for &i in by_x[from..].iter().take_while(|&&i| ends[i].at.x <= max + CLOSES_MM) {
            met[i] = met[i] || on(&ends[i]);
        }
    };
    for c in paths(&all) {
        meet(c.min.x, c.max.x, &|e| c.e.id() != e.entity && meets(&c, e.at));
    }
    for o in polygons {
        let (min, max) = o.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.x), b.max(p.x)));
        meet(min, max, &|e| (0..o.len()).any(|i| seg_dist(e.at, o[i], o[(i + 1) % o.len()]) <= CLOSES_MM));
    }
    let mut met = met.into_iter();
    ends.retain(|_| met.next() == Some(false));
    ends
}

/// The loose ends of a sketch, `tol` the reach an end has to another curve: the sketcher passes its snap reach so
/// the dots agree with what a snap would join.
pub fn loose_ends(
    solved: &[Entity],
    construction: &dyn Fn(&str) -> bool,
    constraints: &[Value],
    tol: f64,
) -> LooseEnds {
    let profile = profile(solved, construction);
    let mut ends: Vec<End> = Vec::new();
    let mut targets: Vec<End> = Vec::new();
    for e in &profile {
        let mov = movable_ends(e);
        for &p in target_ends(e) {
            let Some(q) = e.ref_point(p) else { continue };
            let r = End { entity: e.id().to_string(), p, at: DVec2::new(q.x, q.y) };
            if mov.contains(&p) {
                ends.push(r.clone());
            }
            targets.push(r);
        }
    }
    if ends.len() > CAP {
        return LooseEnds { capped: true, ..Default::default() };
    }
    let tied = tied_ends(&profile, constraints);
    let cell = tol.max(1e-9);
    let cell_of = |p: DVec2| ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<&End>> = HashMap::new();
    for t in &targets {
        grid.entry(cell_of(t.at)).or_default().push(t);
    }
    let paths = paths(&profile);
    let mut out = LooseEnds::default();
    for end in ends {
        if tied.iter().any(|(id, p)| *id == end.entity && *p == end.p) {
            continue;
        }
        let own = profile.iter().find(|e| e.id() == end.entity).expect("an end of the profile");
        let (cx, cy) = cell_of(end.at);
        let mut best: Option<(&End, f64)> = None;
        for i in -1..=1 {
            for j in -1..=1 {
                for t in grid.get(&(cx + i, cy + j)).into_iter().flatten() {
                    if t.entity == end.entity && (t.p == end.p || !self_closable(own)) {
                        continue;
                    }
                    let d = t.at.distance(end.at);
                    if d <= tol && best.is_none_or(|(_, b)| d < b) {
                        best = Some((t, d));
                    }
                }
            }
        }
        if let Some((t, gap)) = best {
            let touches = Touch::End { entity: t.entity.clone(), p: t.p };
            out.untied.push(Untied { end, touches, gap, tieable: true });
            continue;
        }
        let near = paths
            .iter()
            .filter(|c| c.e.id() != end.entity)
            .filter(|c| !c.pts.is_empty() && end.at.cmpge(c.min - tol).all() && end.at.cmple(c.max + tol).all())
            .map(|c| (c, curve_dist(c, end.at)))
            .filter(|(_, d)| *d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((c, gap)) => {
                let touches = Touch::Curve { entity: c.e.id().to_string() };
                out.untied.push(Untied { end, touches, gap, tieable: curve_tieable(c.e) });
            }
            None => out.open.push(end),
        }
    }
    out
}

/// One coincident or pointOnCurve per tieable untied end, only where it joins something new: a redundant one would
/// over define the solve.
pub fn tie_constraints(le: &LooseEnds, constraints: &[Value]) -> Vec<Value> {
    let mut joins = Joins::of(constraints);
    let mut out = Vec::new();
    for u in le.untied.iter().filter(|u| u.tieable) {
        let (e, p) = (&u.end.entity, u.end.p);
        match &u.touches {
            Touch::End { entity, p: q } => {
                if joins.union((e.clone(), p), (entity.clone(), *q)) {
                    out.push(json!({"type": "coincident", "e1": e, "p1": p, "e2": entity, "p2": q}));
                }
            }
            Touch::Curve { entity } => out.push(json!({"type": "pointOnCurve", "e": e, "p": p, "curve": entity})),
        }
    }
    out
}

fn profile_diag(profile: &[&Entity]) -> f64 {
    let pts: Vec<DVec2> = profile.iter().filter_map(|e| polyline(e)).flatten().collect();
    if pts.is_empty() {
        return 0.0;
    }
    let min = pts.iter().fold(DVec2::INFINITY, |m, p| m.min(*p));
    let max = pts.iter().fold(DVec2::NEG_INFINITY, |m, p| m.max(*p));
    min.distance(max)
}

/// How far across the drawn curves reach, corner to corner.
pub fn profile_span(solved: &[Entity], construction: &dyn Fn(&str) -> bool) -> f64 {
    profile_diag(&profile(solved, construction))
}

pub fn gap_report(
    solved: &[Entity],
    construction: &dyn Fn(&str) -> bool,
    constraints: &[Value],
    reach: f64,
) -> GapReport {
    let le = loose_ends(solved, construction, constraints, reach);
    let tieable = le.untied.iter().filter(|u| u.tieable).count();
    let open = le.open.len();
    if open > 0 {
        let diag = profile_span(solved, construction);
        let far = reach.max((GAP_FRACTION * diag).min(GAP_MAX_MM));
        if far > reach {
            let wide = loose_ends(solved, construction, constraints, far);
            let across: Vec<&Untied> = wide
                .untied
                .iter()
                .filter(|u| le.open.iter().any(|o| o.entity == u.end.entity && o.p == u.end.p))
                .collect();
            if wide.open.is_empty() && across.len() == open && across.iter().all(|u| u.tieable) {
                return GapReport {
                    kind: GapKind::Gap,
                    open,
                    tieable: wide.untied.iter().filter(|u| u.tieable).count(),
                    gap_mm: across.iter().map(|u| u.gap).fold(0.0, f64::max),
                    reach: far,
                };
            }
        }
    }
    let kind = match (tieable, open) {
        (0, 0) => GapKind::None,
        (0, _) => GapKind::Open,
        _ => GapKind::Tieable,
    };
    GapReport { kind, open, tieable, gap_mm: 0.0, reach }
}

/// `Number(v.toPrecision(2))`: two significant digits, no trailing zeros.
pub fn two_digits(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let decimals = (1 - v.abs().log10().floor() as i32).max(0) as usize;
    let step = 10f64.powi(v.abs().log10().floor() as i32 - 1);
    let s = format!("{:.*}", decimals, (v / step).round() * step);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// What Tie Loose Ends says when nothing is in its reach, never "no loose ends" while red ends show.
pub fn nothing_to_tie(le: &LooseEnds, gap: &GapReport) -> String {
    if !le.untied.is_empty() {
        return t("sketch.looseEnds.untied");
    }
    let n = le.open.len();
    match (n, gap.kind) {
        (0, _) => t("sketch.looseEnds.none"),
        (_, GapKind::Gap) => {
            tr!("sketch.looseEnds.tooFarGap", n = n, gap = format!("{} mm", two_digits(gap.gap_mm)))
        }
        _ => tr!("sketch.looseEnds.tooFar", n = n),
    }
}

impl super::Editor {
    /// The open and untied ends the dots show, at the snap's reach.
    pub fn loose_now(&self, reach: f64) -> LooseEnds {
        loose_ends(&self.solved.entities, &|id| self.is_construction(id), &self.constraints, reach)
    }

    /// Ties the untied ends within `snap`, or within `wide` once a person confirmed a gap, one undo step. A tie the
    /// solver would reject is left out so the sketch never turns red. Returns the undo label and, when nothing tied,
    /// the gap a wider reach would close.
    pub fn tie_loose_ends(&mut self, snap: f64, wide: Option<f64>) -> (Option<String>, Option<GapReport>) {
        let le = self.loose_now(snap.max(wide.unwrap_or(0.0)));
        let mut ties = tie_constraints(&le, &self.constraints);
        if ties.is_empty() {
            let gap = gap_report(&self.solved.entities, &|id| self.is_construction(id), &self.constraints, snap);
            self.notice = Some(nothing_to_tie(&le, &gap));
            return (None, (gap.kind == GapKind::Gap).then_some(gap));
        }
        let conflicts = |cs: &[Value]| {
            super::solve::solve(&self.entities, cs, &self.params, super::solve::How::Plain, false).1.conflicts.len()
        };
        let base = self.solved.conflicts.len();
        let mut all = self.constraints.clone();
        all.extend(ties.iter().cloned());
        if conflicts(&all) > base {
            let mut kept: Vec<Value> = Vec::new();
            if ties.len() <= 64 {
                for tie in &ties {
                    let mut trial = self.constraints.clone();
                    trial.extend(kept.iter().cloned());
                    trial.push(tie.clone());
                    if conflicts(&trial) <= base {
                        kept.push(tie.clone());
                    }
                }
            }
            ties = kept;
        }
        if ties.is_empty() {
            self.notice =
                Some(tr!("sketch.mode.tieWouldOverConstrain", reach = if wide.is_some() { "yes" } else { "no" }));
            return (None, None);
        }
        let n = ties.len();
        self.constraints.extend(ties);
        self.resolve(true);
        let after = self.loose_now(snap);
        self.notice = Some(tr!("sketch.mode.tied", n = n, rest = after.open.len() + after.untied.len()));
        (Some(t("tool.tieLooseEnds")), None)
    }
}

#[cfg(test)]
#[path = "loose_tests.rs"]
mod tests;
