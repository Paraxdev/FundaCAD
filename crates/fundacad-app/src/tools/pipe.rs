//! Pipe: a round or hollow tube along a sketch's curves or a chain of edges, the engine's `pipe` feature.

use glam::{DVec2, Vec3};
use serde_json::json;

use super::{along, Doc, Start};
use crate::selection::Selection;
use crate::sketch::loose::polyline;
use crate::sketch::Editor;

pub fn start(doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "pipe", "diameter": 10, "operation": "new"});
    along::lay(&mut f, doc, s);
    Ok(Start { feature: f, need: Vec::new() })
}

/// The middle of the sketch's longest curve and the way square to it in the sketch plane.
pub fn sketch_frame(doc: &Doc, sketch: &str) -> Option<(Vec3, Vec3)> {
    let e = Editor::open(doc, sketch)?;
    let long = |l: &Vec<DVec2>| l.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    let lines = e.solved.entities.iter().filter(|x| !e.is_construction(x.id())).filter_map(polyline);
    let (at, along) = super::rib::middle(&lines.max_by(|a, b| long(a).total_cmp(&long(b)))?)?;
    let o = e.plane.to_3d(at);
    Some((o.as_vec3(), (e.plane.to_3d(at + along.perp()) - o).as_vec3().try_normalize()?))
}

/// The middle of an edge and a way square to it there, level where the edge allows one.
pub fn edge_frame(line: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let half = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() / 2.0;
    let mut left = half;
    let w = line.windows(2).find(|w| {
        left -= w[0].distance(w[1]);
        left <= 0.0
    })?;
    let along = (w[1] - w[0]).try_normalize()?;
    let side = along.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
    Some((w[1] + along * left, side))
}

#[cfg(test)]
#[path = "pipe_tests.rs"]
mod tests;
