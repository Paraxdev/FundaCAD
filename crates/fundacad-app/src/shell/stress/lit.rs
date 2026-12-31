//! The row under the pointer lights its faces and spots in the view.

use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;
use gpui::Context;
use serde_json::Value;

use super::arrows::{face_shapes, faces_named, triangles_of};
use super::model::{Setup, LOAD_COLOR};
use super::probe::{analysed, placed};
use super::{StressPanel, Target};
use crate::viewport::stress_overlay::lit::Lit;
use crate::viewport::stress_overlay::probe::ring;

/// A row's faces on `body` and its spots as discs, None when it has neither there.
pub fn lit_places(s: &Setup, target: Target, body: &Arc<Body>) -> Option<Lit> {
    let (selectors, color): (&[Value], u32) = match target {
        Target::Support(id) => {
            s.supports.iter().find(|x| x.id == id).map(|x| (x.faces.selectors.as_slice(), x.kind.color()))?
        }
        Target::Load(id) => s.loads.iter().find(|l| l.id == id).map(|l| (l.faces.selectors.as_slice(), LOAD_COLOR))?,
    };
    let faces = faces_named(body, &face_shapes(body), selectors);
    let mut triangles: Vec<[Vec3; 3]> =
        triangles_of(body, &faces).into_iter().map(|t| t.map(|p| p.as_vec3())).collect();
    let v3 = |a: [f64; 3]| Vec3::from(a.map(|c| c as f32));
    for (_, _, spot) in placed(s).into_iter().filter(|p| p.0 == target) {
        let at = v3(spot.at);
        let around = ring(at, v3(spot.normal), spot.radius as f32);
        triangles.extend(around.windows(2).map(|w| [at, w[0], w[1]]));
    }
    (!triangles.is_empty()).then(|| Lit::new(triangles, color))
}

impl StressPanel {
    /// Leaving one row after entering the next keeps the new one lit.
    pub(super) fn light_row(&mut self, target: Target, on: bool, cx: &mut Context<Self>) {
        let want = match on {
            true => Some(target),
            false => self.lit.filter(|t| *t != target),
        };
        if want != self.lit {
            self.lit = want;
            self.sync_lit(cx);
        }
    }

    pub(super) fn sync_lit(&mut self, cx: &mut Context<Self>) {
        let lit = self.lit.zip(self.setup.as_ref()).and_then(|(target, s)| {
            let body = analysed(s, self.viewport.read(cx).shown_bodies())?;
            lit_places(s, target, &body)
        });
        self.viewport.update(cx, |v, cx| v.set_stress_lit(lit, cx));
    }
}

#[cfg(test)]
#[path = "lit_tests.rs"]
mod tests;
