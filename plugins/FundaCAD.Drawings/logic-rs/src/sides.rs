//! Which way each view looks at the model.

use serde_json::{json, Value};

use crate::model::Side;

type V = [f64; 3];

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn neg(a: V) -> V {
    a.map(|v| 0.0 - v)
}

/// Toward the viewer and up, for the side of the model that is the drawing's front.
fn front(side: Side) -> (V, V) {
    match side {
        Side::Front | Side::Iso => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        Side::Back => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        Side::Left => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        Side::Right => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        Side::Top => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        Side::Bottom => ([0.0, 0.0, -1.0], [0.0, -1.0, 0.0]),
    }
}

pub fn direction(model_front: Side, view: Side) -> (V, V) {
    let (f, u) = front(model_front);
    let r = cross(u, f);
    match view {
        Side::Front => (f, u),
        Side::Back => (neg(f), u),
        Side::Right => (r, u),
        Side::Left => (neg(r), u),
        Side::Top => (u, neg(f)),
        Side::Bottom => (neg(u), f),
        Side::Iso => ([0, 1, 2].map(|k| f[k] + r[k] + u[k]), u),
    }
}

pub fn request(model_front: Side, views: &[Side], hidden: bool) -> Value {
    let views: Vec<Value> = views
        .iter()
        .map(|v| {
            let (from, up) = direction(model_front, *v);
            json!({"from": from, "up": up})
        })
        .collect();
    json!({"views": views, "hidden": hidden})
}
