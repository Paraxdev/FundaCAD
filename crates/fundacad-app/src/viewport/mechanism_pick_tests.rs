use glam::Vec3;
use gpui::{point, px, Pixels, Point};

use super::*;

/// What the shell's window tests aim at and read, see shell/mechanism_tool_tests.rs.
impl Viewport {
    /// Turns the view until the edge from `a` to `b` of `body` shows clear of the panels, and gives a spot on it.
    pub(crate) fn mechanism_spot(&mut self, body: &str, a: Vec3, b: Vec3) -> Point<Pixels> {
        let mid = (a + b) / 2.0;
        for i in 0..160 {
            if i > 0 {
                (self.win.camera.yaw, self.win.camera.pitch) =
                    ((i % 32) as f32 * 0.2, [0.45, -0.35, 0.9, -0.9, 0.1][i / 32]);
            }
            for k in 1..20 {
                let Some(on) = self.to_screen(a.lerp(b, k as f32 / 20.0)) else { continue };
                let (x, y) = (f32::from(on.x), f32::from(on.y));
                if !(450.0..1100.0).contains(&x) || !(220.0..900.0).contains(&y) {
                    continue;
                }
                for (dx, dy) in [(0., 0.), (2., 0.), (-2., 0.), (0., 2.), (0., -2.)] {
                    let at = on + point(px(dx), px(dy));
                    let found = match self.picks_at(at, self.edge_reach()).1 {
                        Some((_, _, Pick::Edge { body: hit, mid: m, .. })) => {
                            hit == body && Vec3::from(m).distance(mid) < 1e-2
                        }
                        _ => false,
                    };
                    if found {
                        return at;
                    }
                }
            }
        }
        panic!("no spot on {body} from {a} to {b}");
    }

    /// The ends of every edge of `body` as shown.
    pub(crate) fn mechanism_ends(&self, body: &str) -> Vec<Vec3> {
        let i = self.scene.body_index(body).expect("the body is shown");
        self.picking.lines()[i].iter().flat_map(|l| [l[0], l[l.len() - 1]]).collect()
    }

    pub(crate) fn mechanism_prompted(&self) -> Option<String> {
        self.mechanism_prompt()
    }

    pub(crate) fn mechanism_lit(&self) -> usize {
        self.mechanism_picks().len()
    }
}
