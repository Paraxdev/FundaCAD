//! FundaCAD 1's load arrows from stressGlyphs.ts, screen sized arrows drawn over the model with a dark rim: a force's
//! grows with the cube root of the force, a pressure's and own weight's keep one length.

use glam::{Vec2, Vec3};
use gpui::*;

use super::arrow_drag::ArrowGrab;
use crate::viewport::Viewport;

// stress.ts: the length goes with the cube root of the force.
pub const ARROW_UNIT_PX: f64 = 20.;
pub const ARROW_MIN_PX: f64 = 16.;
pub const ARROW_MAX_PX: f64 = 240.;

// stressGlyphs.ts pixel sizes.
const SHAFT_R: f32 = 1.6;
const HEAD_R: f32 = 5.;
const HEAD_LEN: f32 = 13.;
const EDGE_PX: f32 = 1.2;
const EDGE_COLOR: u32 = 0x1b1f24;
const OPACITY: f32 = 0.95;

#[derive(Clone, Debug, PartialEq)]
pub struct LoadArrow {
    /// Where the arrow stands, mm.
    pub at: [f64; 3],
    /// Unit direction as applied, a negative load's sign included.
    pub dir: [f64; 3],
    /// Its length on screen.
    pub px: f64,
    /// Whether it ends at `at` rather than starting there, as a pushing pressure's does.
    pub tip_at_root: bool,
    pub color: u32,
    /// A force's, which a drag of its head can change.
    pub grab: Option<ArrowGrab>,
}

/// stress.ts forceToArrowPx.
pub fn force_to_arrow_px(force: f64) -> f64 {
    let f = force.abs();
    if !(f > 0.) || !f.is_finite() {
        return ARROW_MIN_PX;
    }
    (ARROW_UNIT_PX * f.cbrt()).clamp(ARROW_MIN_PX, ARROW_MAX_PX)
}

/// An arrow as painted, in view pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// Shaft quads and head triangles, the rim's first.
    Side { shaft_edge: [Vec2; 4], head_edge: [Vec2; 3], shaft: [Vec2; 4], head: [Vec2; 3] },
    /// Seen end on: the head's disc and its rim.
    EndOn { at: Vec2 },
}

/// The arrow from `root` to `tip` on screen, `px` long before foreshortening. The cone and shaft keep their pixel
/// widths and shorten along the view, as stressGlyphs.ts's arrow scaled to a pixel's world size does.
pub fn outline(root: Vec2, tip: Vec2, px: f32) -> Outline {
    let along = tip - root;
    let len = along.length();
    if len < HEAD_R || px <= 0. {
        return Outline::EndOn { at: tip };
    }
    let u = along / len;
    let n = u.perp();
    let short = len / px;
    let shaft_len = (px - HEAD_LEN).max(1.) * short;
    let base = root + u * shaft_len;
    let point = base + u * HEAD_LEN * short;
    let quad = |r: f32| [root + n * r, base + n * r, base - n * r, root - n * r];
    Outline::Side {
        shaft_edge: quad(SHAFT_R + EDGE_PX),
        head_edge: [
            base - u * EDGE_PX + n * (HEAD_R + EDGE_PX),
            point + u * 2. * EDGE_PX,
            base - u * EDGE_PX - n * (HEAD_R + EDGE_PX),
        ],
        shaft: quad(SHAFT_R),
        head: [base + n * HEAD_R, point, base - n * HEAD_R],
    }
}

fn fill(points: &[Vec2], origin: Point<Pixels>, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::fill();
    for (i, q) in points.iter().enumerate() {
        let q = point(origin.x + px(q.x), origin.y + px(q.y));
        if i == 0 {
            path.move_to(q);
        } else {
            path.line_to(q);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn disc(at: Vec2, r: f32) -> Vec<Vec2> {
    (0..16).map(|k| at + Vec2::from_angle(k as f32 / 16. * std::f32::consts::TAU) * r).collect()
}

impl Viewport {
    pub fn set_stress_arrows(&mut self, arrows: Vec<LoadArrow>, cx: &mut Context<Self>) {
        if self.stress.arrows != arrows {
            self.stress.arrows = arrows;
            self.drags_follow_arrows();
            cx.notify();
        }
    }

    /// World length of one view pixel at `at`, across the view.
    pub(super) fn stress_world_per_px(&self, at: Vec3) -> Option<f32> {
        let project = self.screen();
        let right = self.win.camera.view().row(0).truncate().normalize_or_zero();
        let d = project(at + right)?.distance(project(at)?);
        (d > 1e-6).then(|| 1. / d)
    }

    pub(in crate::viewport) fn paint_stress_arrows(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let project = self.screen();
        let colour = |c: u32| Hsla { a: OPACITY, ..Hsla::from(rgb(c)) };
        for a in &self.stress.arrows {
            let at = Vec3::new(a.at[0] as f32, a.at[1] as f32, a.at[2] as f32);
            let dir = Vec3::new(a.dir[0] as f32, a.dir[1] as f32, a.dir[2] as f32).normalize_or_zero();
            let length = a.px as f32;
            let Some(k) = self.stress_world_per_px(at) else { continue };
            let (from, to) = if a.tip_at_root { (at - dir * length * k, at) } else { (at, at + dir * length * k) };
            let (Some(root), Some(tip)) = (project(from), project(to)) else { continue };
            let (edge, body) = (colour(EDGE_COLOR), colour(a.color));
            match outline(root, tip, length) {
                Outline::Side { shaft_edge, head_edge, shaft, head } => {
                    fill(&shaft_edge, bounds.origin, edge, window);
                    fill(&head_edge, bounds.origin, edge, window);
                    fill(&shaft, bounds.origin, body, window);
                    fill(&head, bounds.origin, body, window);
                }
                Outline::EndOn { at } => {
                    fill(&disc(at, HEAD_R + EDGE_PX), bounds.origin, edge, window);
                    fill(&disc(at, HEAD_R), bounds.origin, body, window);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "arrows_tests.rs"]
mod tests;
