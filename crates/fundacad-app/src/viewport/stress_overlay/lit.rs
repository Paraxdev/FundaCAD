//! The places of the support or load the panel's pointer is on, washed and outlined in its colour over the model.

use std::collections::HashMap;

use glam::Vec3;
use gpui::*;

use crate::viewport::Viewport;

const WASH: f32 = 0.35;
/// A face with more triangles than this is only outlined.
const WASHED: usize = 6000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lit {
    pub triangles: Vec<[Vec3; 3]>,
    /// The closed or open lines around the faces.
    pub outline: Vec<[Vec3; 2]>,
    pub color: u32,
}

impl Lit {
    pub fn new(triangles: Vec<[Vec3; 3]>, color: u32) -> Self {
        Self { outline: outline(&triangles), triangles, color }
    }
}

/// The edges only one of the triangles has, corners matched by place as each face of a mesh has its own.
pub fn outline(triangles: &[[Vec3; 3]]) -> Vec<[Vec3; 2]> {
    let key = |p: Vec3| p.to_array().map(|c| (c * 1e4).round() as i64);
    let mut seen: HashMap<[[i64; 3]; 2], (usize, [Vec3; 2])> = HashMap::new();
    let mut order = 0;
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let mut ends = [key(a), key(b)];
            ends.sort_unstable();
            if seen.remove(&ends).is_none() {
                seen.insert(ends, (order, [a, b]));
                order += 1;
            }
        }
    }
    let mut left: Vec<_> = seen.into_values().collect();
    left.sort_by_key(|e| e.0);
    left.into_iter().map(|e| e.1).collect()
}

impl Viewport {
    pub fn set_stress_lit(&mut self, lit: Option<Lit>, cx: &mut Context<Self>) {
        if self.stress.lit != lit {
            self.stress.lit = lit;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn stress_lit(&self) -> Option<&Lit> {
        self.stress.lit.as_ref()
    }

    #[cfg(test)]
    pub fn show_only(&mut self, body: std::sync::Arc<fundacad_client::Body>) {
        self.built = vec![body];
    }

    pub(in crate::viewport) fn paint_stress_lit(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let Some(lit) = &self.stress.lit else { return };
        let project = self.screen();
        let at = |q: Vec3| project(q).map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)));
        let color = Hsla::from(rgb(lit.color));
        if lit.triangles.len() <= WASHED {
            let mut wash = PathBuilder::fill();
            for t in &lit.triangles {
                let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else { continue };
                // Only what faces the eye, counterclockwise with y down reading as negative.
                let turn =
                    (b.x - a.x) / px(1.) * ((c.y - a.y) / px(1.)) - (b.y - a.y) / px(1.) * ((c.x - a.x) / px(1.));
                if turn < 0. {
                    wash.move_to(a);
                    wash.line_to(b);
                    wash.line_to(c);
                    wash.close();
                }
            }
            if let Ok(path) = wash.build() {
                window.paint_path(path, Hsla { a: WASH, ..color });
            }
        }
        let mut line = PathBuilder::stroke(px(2.));
        for [a, b] in &lit.outline {
            if let (Some(a), Some(b)) = (at(*a), at(*b)) {
                line.move_to(a);
                line.line_to(b);
            }
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, color);
        }
    }
}

#[cfg(test)]
#[path = "lit_tests.rs"]
mod tests;
