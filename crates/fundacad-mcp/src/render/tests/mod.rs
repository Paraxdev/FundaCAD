//! The rasteriser `view` draws with, tested by counting pixels since it is pure of the wire and of files.

use super as r;
use super::{Canvas, Drawable, Rgb, Vec3, ViewRequest};
use serde_json::{json, Value};

fn box_mesh(size: [f64; 3], centre: [f64; 3], ident: &str) -> Value {
    let [sx, sy, sz] = size;
    let [cx, cy, cz] = centre;
    let (hx, hy, hz) = (sx / 2.0, sy / 2.0, sz / 2.0);
    let v = [
        [cx - hx, cy - hy, cz - hz],
        [cx + hx, cy - hy, cz - hz],
        [cx + hx, cy + hy, cz - hz],
        [cx - hx, cy + hy, cz - hz],
        [cx - hx, cy - hy, cz + hz],
        [cx + hx, cy - hy, cz + hz],
        [cx + hx, cy + hy, cz + hz],
        [cx - hx, cy + hy, cz + hz],
    ];
    let faces = [
        [0, 3, 2],
        [0, 2, 1],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    json!({
        "id": ident,
        "positions": v.iter().flatten().copied().collect::<Vec<f64>>(),
        "indices": faces.iter().flatten().copied().collect::<Vec<i64>>(),
        "faceIds": (0..12).map(|k| k / 2).collect::<Vec<i64>>(),
        "edges": []
    })
}

fn cube(ident: &str) -> Value {
    box_mesh([20.0, 20.0, 20.0], [0.0; 3], ident)
}

fn request(width: u32, height: u32, view: &str) -> ViewRequest {
    ViewRequest {
        width,
        height,
        view: Some(view.into()),
        draw_edges: true,
        section: Value::Null,
        focus: Value::Null,
        ..ViewRequest::default()
    }
}

fn draw(meshes: &[Value], req: &ViewRequest) -> Canvas {
    r::render(meshes, req).expect("these fixtures section cleanly")
}

/// How many pixels are not the background.
fn painted(c: &Canvas) -> usize {
    (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|(x, y)| off_background(c.pixel(*x, *y))).count()
}

fn off_background(p: Rgb) -> bool {
    let bg = r::BACKGROUND;
    (0..3).map(|k| (i32::from(p[k]) - i32::from(bg[k])).abs()).sum::<i32>() > 12
}

fn same(a: &Canvas, b: &Canvas) -> bool {
    a.color == b.color
}

fn channel_sum(c: &Canvas, rows: std::ops::Range<u32>, channel: usize) -> i64 {
    rows.flat_map(|y| (0..c.w).map(move |x| (x, y))).map(|(x, y)| i64::from(c.pixel(x, y)[channel])).sum()
}

mod colors;
mod sections;
mod views;
