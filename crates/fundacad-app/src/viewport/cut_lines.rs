//! The outline of each body's section face, where the plane crosses the body's triangles.

#[cfg(test)]
#[path = "cut_lines_tests.rs"]
mod tests;

use std::sync::Arc;

use fundacad_client::Body;
use glam::{Mat4, Vec3};
use gpui_wgpu::wgpu;
use gpui_wgpu::wgpu::util::DeviceExt as _;

use super::wire::Segment;

/// What `Segment::faint` holds for these lines.
const OUTLINE: f32 = 2.0;

/// `clip` as a body sees it before `m` carries it.
pub fn carried_back(clip: [f32; 4], m: Mat4) -> [f32; 4] {
    // A plane n.p = w holds the points p, so with p = m q it is the row (n, -w) times m.
    let row = m.transpose() * glam::Vec4::new(clip[0], clip[1], clip[2], -clip[3]);
    [row.x, row.y, row.z, -row.w]
}

/// The segments in which the plane `clip`, n.p = w, crosses the triangles of `body`.
pub fn cross(body: &Body, clip: [f32; 4]) -> Vec<Segment> {
    let n = Vec3::new(clip[0], clip[1], clip[2]);
    let at = |i: u32| body.positions.get(i as usize * 3..i as usize * 3 + 3).map(Vec3::from_slice);
    let mut out = Vec::new();
    for t in body.indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else { continue };
        let side = [a, b, c].map(|p| n.dot(p) - clip[3]);
        // A corner in the plane counts as above it, so an edge in the plane is drawn by the triangle below alone.
        let above = side.map(|s| s >= 0.0);
        if above[0] == above[1] && above[1] == above[2] {
            continue;
        }
        let mut ends = [Vec3::ZERO; 2];
        let mut found = 0;
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if above[i] != above[j] {
                let p = [a, b, c];
                ends[found.min(1)] = p[i].lerp(p[j], side[i] / (side[i] - side[j]));
                found += 1;
            }
        }
        if ends[0].distance_squared(ends[1]) > 0.0 {
            out.push(Segment { a: ends[0].into(), b: ends[1].into(), faint: OUTLINE });
        }
    }
    out
}

#[derive(Clone)]
pub struct Drawn {
    pub segments: wgpu::Buffer,
    pub count: u32,
}

struct Made {
    of: Arc<Body>,
    clip: [f32; 4],
    drawn: Option<Drawn>,
}

/// The outlines of the frame before, kept while the body and the plane stay.
#[derive(Default)]
pub struct CutLines {
    made: Vec<Made>,
}

impl CutLines {
    pub fn of<'a>(
        &mut self,
        device: &wgpu::Device,
        cut: impl Iterator<Item = (usize, &'a Arc<Body>, [f32; 4])>,
    ) -> Vec<(usize, Drawn)> {
        let mut before: std::collections::HashMap<_, _> =
            std::mem::take(&mut self.made).into_iter().map(|m| (Arc::as_ptr(&m.of), m)).collect();
        let mut out = Vec::new();
        for (i, body, clip) in cut {
            let kept = before.remove(&Arc::as_ptr(body)).filter(|m| m.clip == clip);
            let made = kept.unwrap_or_else(|| {
                let lines = cross(body, clip);
                let drawn = (!lines.is_empty()).then(|| Drawn {
                    segments: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("section outline"),
                        contents: bytemuck::cast_slice(&lines),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    count: lines.len() as u32,
                });
                Made { of: body.clone(), clip, drawn }
            });
            out.extend(made.drawn.clone().map(|d| (i, d)));
            self.made.push(made);
        }
        out
    }
}
