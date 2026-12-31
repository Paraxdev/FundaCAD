//! What the tools for two fitting parts share: the picked faces in order, checks against the bodies, plain messages.

use crate::fundacad::plugin::types::BooleanOp;
use crate::g::{self, py_g, V};
use crate::read::plane_of;
use crate::{feature, kernel, Shape};

const PROBE_RADIUS: f64 = 0.02;

/// A picked flat face with the body it belongs to.
pub struct Seat {
    pub body: u32,
    pub name: String,
    pub shape: Shape,
    pub face: Shape,
    /// Out of the material.
    pub n: V,
    pub p: V,
}

/// The picked bodies in pick order, each with its flat faces.
pub fn seats(label: &str, field: &str) -> Result<Vec<Vec<Seat>>, String> {
    feature::pick_faces(field, label)?
        .into_iter()
        .map(|p| {
            let name = feature::body_name(p.body)?;
            p.items
                .into_iter()
                .map(|face| {
                    let (n, at) =
                        plane_of(&face).ok_or_else(|| format!("{label}: the face picked on {name} is not flat"))?;
                    Ok(Seat { body: p.body, name: name.clone(), shape: feature::body_shape(p.body)?, face, n, p: at })
                })
                .collect()
        })
        .collect()
}

pub fn mm(v: f64) -> String {
    py_g((v * 100.0).round() / 100.0 + 0.0)
}

pub fn above_zero(label: &str, what: &str, v: f64) -> Result<f64, String> {
    if v > 0.0 {
        Ok(v)
    } else {
        Err(format!("{label}: the {what} must be greater than 0 (got {})", py_g(v)))
    }
}

pub fn not_below_zero(label: &str, what: &str, v: f64) -> Result<f64, String> {
    if v >= 0.0 {
        Ok(v)
    } else {
        Err(format!("{label}: the {what} must not be below 0 (got {})", py_g(v)))
    }
}

pub fn note(kind: &str, reason: String) {
    let entry = serde_json::json!({
        "kind": kind, "code": kind, "resolved": 1, "confidence": 1.0, "lossy": false, "reason": reason,
    });
    feature::diagnostic(&entry.to_string());
}

pub fn shared_volume(a: &Shape, b: &Shape) -> f64 {
    g::common(a, b).map_or(0.0, |s| s.volume().max(0.0))
}

/// Whether the body has material everywhere in `region`.
pub fn full(body: &Shape, region: &Shape) -> bool {
    let v = region.volume();
    (shared_volume(body, region) - v).abs() <= v * 2e-3
}

pub fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= a.abs().max(b.abs()) * 5e-3
}

/// The stretches of material a thin probe meets from `p` along `d`, as distances in order.
pub fn material_along(body: &Shape, p: V, d: V, length: f64) -> Vec<(f64, f64)> {
    let Ok(probe) = kernel::make_cylinder(p, d, PROBE_RADIUS, length) else { return Vec::new() };
    let Ok(met) = kernel::boolean(BooleanOp::Common, body, &[&probe]) else { return Vec::new() };
    let mut runs: Vec<(f64, f64)> = met
        .solids()
        .iter()
        .filter_map(|s| {
            let ts: Vec<f64> = s.sample_edges(4).into_iter().map(|q| g::dot(g::sub(q, p), d)).collect();
            let lo = ts.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (hi > lo).then_some((lo, hi))
        })
        .collect();
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    runs
}
