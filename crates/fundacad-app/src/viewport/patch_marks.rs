//! The edges a Surface Patch cannot meet as asked, marked and named in the view while the step is edited.

#[cfg(test)]
#[path = "patch_marks_tests.rs"]
mod tests;

use glam::Vec2;
use gpui::*;
use serde_json::Value;

use super::key_aim::stroke;
use super::resolve::{resolve_with, Boxes};
use super::{edges, Viewport};
use crate::i18n::{t, tr};
use crate::selection::Pick;
use crate::theme::S_5;
use crate::ui::chip::{Chip, Tone};

pub(super) const MISSES: &str = "patchMisses";

/// An edge of the loop on the current build, and how the patch misses the face beside it.
pub(super) struct Miss {
    pub body: usize,
    pub edge: usize,
    pub label: String,
}

impl Viewport {
    pub(super) fn patch_misses(&self) -> Vec<Miss> {
        let Some(tool) = self.tool.as_ref() else { return Vec::new() };
        let said = self.reported.misses.iter().filter(|d| d["feature_id"] == *tool.feature);
        let mut boxes = Boxes::default();
        said.filter_map(|d| {
            let found = resolve_with(&self.scene, self.picking.lines(), d.get("edge")?, &mut boxes);
            let Some(Pick::Edge { body, edge, .. }) = found else { return None };
            let label = match d.get("slopeOff").and_then(Value::as_f64) {
                Some(n) => tr!("tool.fillSurface.slopeOff", n = (n * 10.0).round() / 10.0),
                None => t("tool.fillSurface.bendOff"),
            };
            Some(Miss { body: self.scene.body_index(&body)?, edge: edge as usize, label })
        })
        .collect()
    }

    pub(super) fn paint_patch_misses(&self, color: Hsla, window: &mut Window) {
        for m in self.patch_misses() {
            let Some(line) = self.picking.lines().get(m.body).and_then(|l| l.get(m.edge)) else { continue };
            let apart = self.apart_of(m.body);
            let on = |p: &glam::Vec3| self.to_screen(*p + apart).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()));
            let line: Vec<Vec2> = line.iter().filter_map(on).collect();
            if line.len() > 1 {
                stroke(window, &line, 3.0, color);
            }
        }
    }

    pub(super) fn patch_layer(&self) -> Option<AnyElement> {
        let misses = self.patch_misses();
        if misses.is_empty() {
            return None;
        }
        let mut layer = div().absolute().top_0().left_0().size_full();
        for m in misses {
            let Some(mid) = self.picking.lines().get(m.body).and_then(|l| edges::midpoint(l.get(m.edge)?)) else {
                continue;
            };
            let Some(at) = self.to_screen(mid + self.apart_of(m.body)) else { continue };
            let at = at - self.win.bounds.origin;
            let chip = Chip::pill(m.label).tone(Tone::Warn).icon("warning");
            let held = div().absolute().left(at.x).top(at.y - px(S_5)).size_0();
            layer = layer
                .child(held.debug_selector(|| "patch-miss".into()).flex().items_center().justify_center().child(chip));
        }
        Some(layer.into_any_element())
    }
}
