//! Rib and Web: a wall from the open lines of a sketch up to the part, the engine's `rib` feature.

use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};

use glam::{DVec2, Vec3};
use serde_json::{json, Value};

use super::{Doc, Start, Target};
use crate::i18n::t;
use crate::selection::{Pick, PickKind, Selection};
use crate::sketch::loose::{loose_ends, polyline, Touch};
use crate::sketch::Editor;

pub const LINE: Target = Target { field: "sketch", kind: PickKind::Sketch, many: false };
const TOUCH_MM: f64 = 1e-3;
/// The engine's: the sharpest angle at which two of three or more joined lines still run on as one wall.
const SHARPEST_MITRE_DEG: f64 = 20.0;

/// The ids of the curves with a free end, which is what makes a chain open.
fn open_curves(e: &Editor) -> Vec<String> {
    let ends = loose_ends(&e.solved.entities, &|id| e.is_construction(id), &[], TOUCH_MM);
    let on_curve = ends.untied.into_iter().filter(|u| matches!(u.touches, Touch::Curve { .. })).map(|u| u.end);
    ends.open.into_iter().chain(on_curve).map(|end| end.entity).collect()
}

/// Why `sketch` cannot carry a rib or a web, None when it has an open line.
pub fn refusal(doc: &Doc, sketch: &str) -> Option<String> {
    let e = Editor::open(doc, sketch)?;
    let closed = !e.regions().is_empty();
    open_curves(&e).is_empty().then(|| t(if closed { "tool.rib.onlyAreas" } else { "tool.rib.needLine" }))
}

fn start(kind: &str, doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "rib", "kind": kind, "thickness": 2, "side": "center"});
    let picked = s.picks.iter().find_map(|p| match p {
        Pick::Sketch { feature } | Pick::Area { sketch: feature, .. } => Some(feature),
        _ => None,
    });
    match picked {
        Some(sketch) => {
            if let Some(why) = refusal(doc, sketch) {
                return Err(why);
            }
            f["sketch"] = json!(sketch);
        }
        None if crate::sketch::areas::shown_editors(doc, true, None).all(|e| open_curves(&e).is_empty()) => {
            return Err(t("tool.rib.needLine"));
        }
        None => {}
    }
    Ok(Start { feature: f, need: vec![LINE] })
}

pub fn rib(doc: &Doc, s: &Selection) -> Result<Start, String> {
    start("rib", doc, s)
}

pub fn web(doc: &Doc, s: &Selection) -> Result<Start, String> {
    start("web", doc, s)
}

pub fn centred(f: &Value) -> bool {
    !matches!(f.get("side").and_then(Value::as_str), Some("inside" | "outside"))
}

/// The middle of the wall's first open line, and the way its thickness grows off it: along the sketch normal for a
/// rib, to the hollow side of the line for a web, the other way on the outside.
pub fn frame(doc: &Doc, f: &Value) -> Option<(Vec3, Vec3)> {
    let e = Editor::open(doc, f.get("sketch")?.as_str()?)?;
    let open = open_curves(&e);
    let named = f.get("curves").and_then(Value::as_array).filter(|a| !a.is_empty());
    let chosen = |id: &str| named.is_none_or(|a| a.iter().any(|c| c.as_str() == Some(id)));
    let id = open.iter().find(|id| chosen(id))?;
    let curve = |x: &&fundacad_sketch::Entity| chosen(x.id()) && !e.is_construction(x.id());
    let (ids, lines): (Vec<&str>, Vec<Vec<DVec2>>) =
        e.solved.entities.iter().filter(curve).filter_map(|x| Some((x.id(), polyline(x)?))).unzip();
    let own = ids.iter().position(|x| x == id)?;
    let (at, along) = middle(&lines[own])?;
    let web = f.get("kind").and_then(Value::as_str) == Some("web");
    let n = if web {
        let off = if hollow_left(&lines, own) { along.perp() } else { -along.perp() };
        e.plane.to_3d(at + off) - e.plane.to_3d(at)
    } else {
        e.plane.n
    };
    let n = n.as_vec3().try_normalize()?;
    let outside = f.get("side").and_then(Value::as_str) == Some("outside");
    Some((e.plane.to_3d(at).as_vec3(), if outside { -n } else { n }))
}

/// Where a curve's end (its last point when `.1`) is and the way the curve leaves it.
fn end_of(lines: &[Vec<DVec2>], (i, last): (usize, bool)) -> Option<(DVec2, DVec2)> {
    let l = &lines[i];
    let n = l.len().checked_sub(2)?;
    let (p, q) = if last { (l[n + 1], l[n]) } else { (l[0], l[1]) };
    Some((p, (q - p).normalize_or_zero()))
}

/// The curve end that runs on from `end` as one wall, by the engine's rule in `thin::chains`: the only other one
/// there, or of more the two beside an empty half plane.
fn runs_on(lines: &[Vec<DVec2>], end: (usize, bool)) -> Option<(usize, bool)> {
    const JOINED: f64 = 1e-5;
    let (at, _) = end_of(lines, end)?;
    let mut here: Vec<(f64, (usize, bool))> = (0..lines.len())
        .flat_map(|i| [(i, false), (i, true)])
        .filter_map(|e| {
            let (p, way) = end_of(lines, e)?;
            (p.distance(at) <= JOINED).then(|| (way.to_angle(), e))
        })
        .collect();
    here.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pair = match here.len() {
        2 => [here[0].1, here[1].1],
        n if n > 2 => (0..n).find_map(|j| {
            let (a, b) = (here[j], here[(j + 1) % n]);
            let between = TAU - (b.0 - a.0).rem_euclid(TAU);
            (between < PI - 1e-9 && between > SHARPEST_MITRE_DEG.to_radians()).then_some([a.1, b.1])
        })?,
        _ => return None,
    };
    pair.contains(&end).then(|| pair[usize::from(pair[0] == end)])
}

/// Whether the inside of the wall along the chain through curve `own` lies left of that curve as drawn: the engine's
/// `thin::inside_left`, the side the chain turns to, or the left of its first curve when it runs straight.
fn hollow_left(lines: &[Vec<DVec2>], own: usize) -> bool {
    let mut chain = VecDeque::from([(own, false)]);
    for ahead in [true, false] {
        let mut end = (own, ahead);
        while let Some((i, last)) = runs_on(lines, end).filter(|n| chain.iter().all(|c| c.0 != n.0)) {
            if ahead {
                chain.push_back((i, last));
            } else {
                chain.push_front((i, !last));
            }
            end = (i, !last);
        }
    }
    let ways: Vec<Vec<DVec2>> = chain
        .iter()
        .map(|&(i, turned)| {
            let w = lines[i].windows(2).map(|w| w[1] - w[0]);
            if turned {
                w.rev().map(|d| -d).collect()
            } else {
                w.collect()
            }
        })
        .collect();
    // A round end turns on for half a step past the middle of its last chord.
    let half = |w: &[DVec2]| if let [a, b] = w { a.angle_to(*b) / 2.0 } else { 0.0 };
    let (first, last) = (&ways[0], &ways[ways.len() - 1]);
    let ends =
        half(first.get(..2).unwrap_or_default()) + half(last.get(last.len().saturating_sub(2)..).unwrap_or_default());
    let turn: f64 = ends + ways.concat().windows(2).map(|w| w[0].angle_to(w[1])).sum::<f64>();
    if turn.abs() < 1e-6 {
        !chain.iter().min_by_key(|c| c.0).is_some_and(|c| c.1)
    } else {
        turn > 0.0
    }
}

pub(super) fn middle(line: &[DVec2]) -> Option<(DVec2, DVec2)> {
    let mut left = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() / 2.0;
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        if long > 0.0 && left <= long {
            let along = (w[1] - w[0]) / long;
            return Some((w[0] + along * left, along));
        }
        left -= long;
    }
    None
}

#[cfg(test)]
#[path = "rib_tests.rs"]
mod tests;
