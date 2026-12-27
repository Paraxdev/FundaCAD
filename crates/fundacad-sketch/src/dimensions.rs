//! Holding fixed corners while a driving dimension resizes a turned rectangle.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::geom::{coinc_key, rect_corners};
use crate::{Constraint, DragRefused, Entity};

/// The solver keeps a turned rectangle rigid and refuses every dimension that would change it, so one between its own
/// corners and sides sets its width or height here. A fixed corner stays, else the one the dimension starts at, and with
/// fixed corners on both sides the size is left for the solver to refuse.
pub fn size_turned(resolved: &mut [Entity], doc: &[Value], cs: &[Constraint]) {
    let pinned = pinned_corners(resolved, cs);
    for c in cs.iter().filter(|c| !c.is_driven()) {
        let (line, value) = match c {
            Constraint::Distance { line, value, .. } | Constraint::P2lDistance { line, value, .. } => (line, *value),
            _ => continue,
        };
        let Some((rect, side)) =
            line.split_once('~').and_then(|(id, k)| Some((id, k.parse::<usize>().ok()?))).filter(|(_, k)| *k < 4)
        else {
            continue;
        };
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
pub fn pinned_at(resolved: &[Entity], cs: &[Constraint]) -> HashMap<(i64, i64), DragRefused> {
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
