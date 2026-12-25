//! The document's sketch JSON through the native solver and back.

use std::collections::{HashMap, HashSet};

use fundacad_core::schema::sketch::SketchEntity;
use fundacad_sketch::compile::constraint_index_of;
use fundacad_sketch::geom::{coinc_key, rect_corners, v};
use fundacad_sketch::solver::SolveError;
use fundacad_sketch::{
    compile_and_solve, resolve_entities, shape_freedom, solve_keeping_axes, write_back, Constraint, DragRefused,
    DragReq, Entity, Freedom, SolveOpts, SolvePass,
};
use glam::DVec2;
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default)]
pub struct Solved {
    pub entities: Vec<Entity>,
    pub dof: i32,
    pub ok: bool,
    /// Constraint indices that cannot all hold.
    pub conflicts: HashSet<usize>,
    pub over: HashSet<usize>,
    pub freedom: Option<HashMap<String, Freedom>>,
    /// Soft relations this solve let go of, as indices into the constraints it was given.
    pub released: Vec<usize>,
    /// Why the grabbed point of a drag cannot move.
    pub refused: Option<DragRefused>,
}

/// A relation a snap implied while drawing: kept while it holds, let go when an edit or a drag would break it.
pub fn is_soft(c: &Value) -> bool {
    c.get("soft").and_then(Value::as_bool) == Some(true)
}

pub fn params(doc: &Map<String, Value>) -> HashMap<String, f64> {
    doc.get("parameters")
        .and_then(Value::as_object)
        .map(|p| p.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect())
        .unwrap_or_default()
}

fn core(entities: &[Value]) -> Vec<SketchEntity> {
    entities.iter().filter_map(|e| serde_json::from_value(e.clone()).ok()).collect()
}

pub fn constraints(cs: &[Value]) -> Vec<Constraint> {
    cs.iter().map(|c| serde_json::from_value(c.clone()).unwrap_or(Constraint::Unknown)).collect()
}

pub fn resolve(entities: &[Value], params: &HashMap<String, f64>) -> Vec<Entity> {
    resolve_entities(&core(entities), &|n| params.get(n).copied())
}

fn keys(ids: &[String]) -> HashSet<usize> {
    ids.iter().filter_map(|k| constraint_index_of(k)).collect()
}

#[derive(Clone, Copy, Debug)]
pub enum How {
    Plain,
    /// The point at the first position dragged to the second; a soft relation that keeps it further than the reach (mm)
    /// from there lets go.
    Drag(DVec2, DVec2, f64),
    /// After a typed number: drawn axes hold and the anchor stays put.
    Typed(Option<DVec2>),
}

/// Solves, with an optional drag of the point at `from` to `to`, and writes the solved numbers into a copy of the
/// entities. A field holding a parameter name keeps it, the engine resolves it.
pub fn solve(
    entities: &[Value],
    cs: &[Value],
    params: &HashMap<String, f64>,
    how: How,
    freedom: bool,
) -> (Vec<Value>, Solved) {
    let mut resolved = resolve(entities, params);
    let constraints = constraints(cs);
    if matches!(how, How::Typed(_)) {
        size_turned(&mut resolved, entities, &constraints);
    }
    let run = |mask: &[usize]| {
        let cs: Vec<Constraint> = (constraints.iter().enumerate())
            .map(|(i, c)| if mask.contains(&i) { Constraint::Unknown } else { c.clone() })
            .collect();
        match how {
            How::Plain => compile_and_solve(&resolved, &cs, None, &SolveOpts::default()),
            How::Drag(a, b, _) => {
                let drag = DragReq { from: v(a.x, a.y), to: v(b.x, b.y) };
                compile_and_solve(&resolved, &cs, Some(drag), &SolveOpts::default())
            }
            How::Typed(anchor) => solve_keeping_axes(&resolved, &cs, anchor.map(|a| v(a.x, a.y))),
        }
    };
    let (pass, released) = match run(&[]) {
        Ok(p) => let_go(p, cs, &resolved, how, &run),
        Err(e) => Err(e),
    }
    .map_or_else(
        |e| {
            log::warn!("sketch solve: {e:?}");
            (None, Vec::new())
        },
        |(p, r)| (Some(p), r),
    );
    let Some(pass) = pass else {
        return (entities.to_vec(), Solved { entities: resolved, ..Default::default() });
    };
    let out = entities
        .iter()
        .map(|e| {
            let Ok(doc) = serde_json::from_value::<SketchEntity>(e.clone()) else { return e.clone() };
            let id = doc.id().unwrap_or_default().to_string();
            let Some(s) = pass.entities.iter().find(|s| s.id() == id) else { return e.clone() };
            let mut written = serde_json::to_value(write_back(&doc, s)).unwrap_or_else(|_| e.clone());
            if let (Some(w), Some(o)) = (written.as_object_mut(), e.as_object()) {
                for (k, val) in
                    o.iter().filter(|(k, val)| (val.is_string() || *k == "dimPlace") && *k != "id" && *k != "type")
                {
                    w.insert(k.clone(), val.clone());
                }
            }
            written
        })
        .collect();
    let freedom = if freedom && pass.ok && pass.conflicts.is_empty() {
        let kept: Vec<Constraint> =
            constraints.iter().enumerate().filter(|(i, _)| !released.contains(i)).map(|(_, c)| c.clone()).collect();
        shape_freedom(&pass.entities, &kept)
    } else {
        None
    };
    let solved = Solved {
        dof: pass.dof,
        ok: pass.ok,
        conflicts: keys(&pass.conflicts),
        over: keys(&pass.over_defined),
        entities: pass.entities,
        freedom,
        released,
        refused: pass.drag_refused,
    };
    (out, solved)
}

/// The solver keeps a turned rectangle rigid and refuses every dimension that would change it, so one between its own
/// corners and sides sets its width or height here. A fixed corner stays, else the one the dimension starts at, and with
/// fixed corners on both sides the size is left for the solver to refuse.
fn size_turned(resolved: &mut [Entity], doc: &[Value], cs: &[Constraint]) {
    let pinned = pinned_corners(resolved, cs);
    for c in cs.iter().filter(|c| !c.is_driven()) {
        let (line, value) = match c {
            Constraint::Distance { line, value, .. } | Constraint::P2lDistance { line, value, .. } => (line, *value),
            _ => continue,
        };
        let Some((rect, side)) = super::dims::edge(line).filter(|(_, k)| *k < 4) else { continue };
        let (corner, wide) = match c {
            Constraint::P2lDistance { e, p, .. } => {
                let Some(k) = (0..4).find(|k| e == rect && *p == *k as f64) else { continue };
                if k == side || k == (side + 1) % 4 {
                    continue;
                }
                (k, side % 2 == 1)
            }
            _ => (side, side % 2 == 0),
        };
        let field = if wide { "width" } else { "height" };
        if doc.iter().any(|d| d["id"] == rect && d[field].is_string()) {
            continue;
        }
        for e in resolved.iter_mut().filter(|e| e.id() == rect) {
            let Entity::Rectangle { x, y, width, height, angle, .. } = e else { continue };
            let size = if wide { &mut *width } else { &mut *height };
            if *angle == 0.0 || angle.is_nan() || (*size - value).abs() < 1e-9 {
                continue;
            }
            // Corners 0 and 3 share one end of the width, 0 and 1 one end of the height.
            let far = |k: usize| if wide { k == 1 || k == 2 } else { k >= 2 };
            let held: Vec<usize> = (0..4).filter(|k| pinned.contains(&(rect.to_string(), *k))).collect();
            if held.iter().any(|k| far(*k)) && held.iter().any(|k| !far(*k)) {
                continue;
            }
            let corner = held.first().copied().unwrap_or(corner);
            let was = rect_corners(*x, *y, *width, *height, *angle)[corner];
            *(if wide { &mut *width } else { &mut *height }) = value;
            let now = rect_corners(*x, *y, *width, *height, *angle)[corner];
            (*x, *y) = (*x + was.x - now.x, *y + was.y - now.y);
        }
    }
}

/// Where a fixed point or an end of projected geometry holds everything there, the solver merges points by position.
pub(super) fn pinned_at(resolved: &[Entity], cs: &[Constraint]) -> HashMap<(i64, i64), DragRefused> {
    let mut at = HashMap::new();
    for c in cs {
        let Constraint::Fix { e, p } = c else { continue };
        let points = resolved.iter().find(|r| r.id() == e).map(Entity::dim_ref_points).unwrap_or_default();
        at.extend(points.iter().filter(|(k, _)| *k as f64 == *p).map(|(_, q)| (coinc_key(q.x, q.y), DragRefused::Fix)));
    }
    for e in resolved.iter().filter(|e| matches!(e, Entity::Projected { .. })) {
        at.extend(e.dim_ref_points().iter().map(|(_, q)| (coinc_key(q.x, q.y), DragRefused::Projected)));
    }
    at
}

fn pinned_corners(resolved: &[Entity], cs: &[Constraint]) -> HashSet<(String, usize)> {
    let at = pinned_at(resolved, cs);
    let mut out = HashSet::new();
    for e in resolved {
        let Entity::Rectangle { id, x, y, width, height, angle } = e else { continue };
        let corners = rect_corners(*x, *y, *width, *height, *angle);
        out.extend(
            (0..4).filter(|k| at.contains_key(&coinc_key(corners[*k].x, corners[*k].y))).map(|k| (id.clone(), k)),
        );
    }
    out
}

/// A drag tries this many soft relations one at a time before all of them, it solves again on every frame.
const MAX_SINGLE_TRIES: usize = 4;

fn holds(p: &SolvePass) -> bool {
    p.ok && p.conflicts.is_empty()
}

/// The first mask whose solve holds, with that solve, so a soft relation never blocks an edit.
fn first_holding(
    masks: Vec<Vec<usize>>,
    run: &dyn Fn(&[usize]) -> Result<SolvePass, SolveError>,
    reaches: &dyn Fn(&SolvePass) -> bool,
) -> Option<(SolvePass, Vec<usize>)> {
    let mut tried: Vec<Vec<usize>> = Vec::new();
    for m in masks.into_iter().filter(|m| !m.is_empty()) {
        if tried.contains(&m) {
            continue;
        }
        if let Ok(p) = run(&m) {
            if holds(&p) && reaches(&p) {
                return Some((p, m));
            }
        }
        tried.push(m);
    }
    None
}

/// Lets go of the soft relations a failing solve blames, else all of them, and on a drag of the ones that keep the
/// grabbed point off the cursor: those touching a shape at the grabbed point, one at a time before all together.
fn let_go(
    pass: SolvePass,
    cs: &[Value],
    resolved: &[Entity],
    how: How,
    run: &dyn Fn(&[usize]) -> Result<SolvePass, SolveError>,
) -> Result<(SolvePass, Vec<usize>), SolveError> {
    let soft: Vec<usize> = cs.iter().enumerate().filter(|(_, c)| is_soft(c)).map(|(i, _)| i).collect();
    if soft.is_empty() {
        return Ok((pass, Vec::new()));
    }
    let touches = |i: usize, ids: &[String]| super::glyphs::shapes_of(&cs[i]).iter().any(|s| ids.contains(s));
    if !holds(&pass) {
        let blamed: HashSet<usize> = keys(&pass.conflicts).union(&keys(&pass.over_defined)).copied().collect();
        let first: Vec<usize> = soft.iter().copied().filter(|i| blamed.contains(i)).collect();
        let shapes: Vec<String> = blamed.iter().filter_map(|&i| cs.get(i)).flat_map(super::glyphs::shapes_of).collect();
        let near: Vec<usize> = soft.iter().copied().filter(|&i| touches(i, &shapes)).collect();
        return Ok(first_holding(vec![first, near, soft], run, &|_| true).unwrap_or((pass, Vec::new())));
    }
    let How::Drag(from, to, reach) = how else { return Ok((pass, Vec::new())) };
    let grabbed: Vec<(String, i64)> = (resolved.iter())
        .flat_map(|e| e.dim_ref_points().into_iter().map(move |(k, q)| (e.id().to_string(), k, q)))
        .filter(|(_, _, q)| DVec2::new(q.x, q.y).distance(from) <= 1e-9)
        .map(|(id, k, _)| (id, k))
        .collect();
    let ids: Vec<String> = grabbed.iter().map(|(id, _)| id.clone()).collect();
    let near: Vec<usize> = soft.iter().copied().filter(|&i| touches(i, &ids)).collect();
    if near.is_empty() {
        return Ok((pass, Vec::new()));
    }
    // Shapes sharing the grabbed position need not have merged into one solver point, so any of them reaching counts.
    let reaches = |p: &SolvePass| {
        grabbed.iter().any(|(id, k)| {
            let at = p.entities.iter().find(|e| e.id() == id).and_then(|e| e.ref_point(*k));
            at.is_none_or(|q| DVec2::new(q.x, q.y).distance(to) <= reach)
        })
    };
    if reaches(&pass) {
        return Ok((pass, Vec::new()));
    }
    let mut masks: Vec<Vec<usize>> = near.iter().take(MAX_SINGLE_TRIES).map(|&i| vec![i]).collect();
    masks.push(near);
    Ok(first_holding(masks, run, &reaches).unwrap_or((pass, Vec::new())))
}

/// Drops the soft relations `solved` let go of from `cs` and returns them, renumbering the conflict and redundancy
/// sets.
pub fn drop_released(cs: &mut Vec<Value>, solved: &mut Solved) -> Vec<Value> {
    if solved.released.is_empty() {
        return Vec::new();
    }
    let mut gone = std::mem::take(&mut solved.released);
    gone.sort_unstable();
    let shift = |set: &HashSet<usize>| -> HashSet<usize> {
        set.iter().filter(|i| !gone.contains(i)).map(|&i| i - gone.iter().filter(|&&g| g < i).count()).collect()
    };
    (solved.conflicts, solved.over) = (shift(&solved.conflicts), shift(&solved.over));
    let mut out = Vec::new();
    for &i in gone.iter().rev() {
        if i < cs.len() {
            out.push(cs.remove(i));
        }
    }
    out.reverse();
    out
}

/// The names of relations, for a line saying they were let go.
pub fn names_of(cs: &[Value]) -> Vec<String> {
    cs.iter()
        .map(|c| super::relations::face(c.get("type").and_then(Value::as_str).unwrap_or_default()).1)
        .filter(|k| !k.is_empty())
        .map(crate::i18n::t)
        .collect()
}

/// The status line naming the soft relations let go, None when there are none.
pub fn let_go_line(names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| crate::i18n::tr!("sketch.soft.letGo", what = names.join(", ")))
}

/// The sketch feature `id` solved again and its entities rewritten, after one of its numbers changed.
/// `key` names the dimension that changed, its first point stays put. The names of the soft relations it let go.
pub fn resolve_feature(doc: &mut Map<String, Value>, id: &str, key: Option<&str>) -> Vec<String> {
    let params = params(doc);
    let Some(f) = doc
        .get_mut("features")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(id)))
        .and_then(Value::as_object_mut)
    else {
        return Vec::new();
    };
    if let Some(es) = f.get_mut("entities").and_then(Value::as_array_mut) {
        super::dims::fold_diameters(es);
    }
    let list = |k: &str| f.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (entities, cs) = (list("entities"), list("constraints"));
    let anchor =
        key.and_then(|k| super::dims::feature_dims(f, &params).into_iter().find(|d| d.key == k)).map(|d| d.from);
    let (out, mut solved) = solve(&entities, &cs, &params, How::Typed(anchor), false);
    if solved.ok {
        f.insert("entities".into(), Value::Array(out));
        let mut cs = cs;
        let gone = drop_released(&mut cs, &mut solved);
        if !gone.is_empty() {
            f.insert("constraints".into(), Value::Array(cs));
            return names_of(&gone);
        }
    }
    Vec::new()
}

/// Every sketch with constraints solved again, after a parameter changed.
pub fn resolve_sketches(doc: &mut Map<String, Value>) -> Vec<String> {
    let ids: Vec<String> = doc
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| f["type"] == "sketch" && f.get("constraints").is_some())
        .filter_map(|f| f["id"].as_str().map(String::from))
        .collect();
    ids.iter().flat_map(|id| resolve_feature(doc, id, None)).collect()
}
