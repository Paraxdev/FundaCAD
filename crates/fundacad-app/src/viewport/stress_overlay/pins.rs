//! FundaCAD 1's pinned support axes from stressGlyphs.ts: a thin line in the support's colour, drawn over the model.

use gpui::*;

use crate::viewport::Viewport;

const OPACITY: f32 = 0.95;

#[derive(Clone, Debug, PartialEq)]
pub struct PinAxis {
    /// The ends of the line, mm.
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub color: u32,
}

impl Viewport {
    pub fn set_stress_pins(&mut self, pins: Vec<PinAxis>, cx: &mut Context<Self>) {
        if self.stress.pins != pins {
            self.stress.pins = pins;
            cx.notify();
        }
    }

    pub(in crate::viewport) fn paint_stress_pins(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let project = self.screen();
        let at = |p: [f64; 3]| project(glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32));
        for p in &self.stress.pins {
            let (Some(a), Some(b)) = (at(p.from), at(p.to)) else { continue };
            let mut path = PathBuilder::stroke(px(1.));
            path.move_to(point(bounds.origin.x + px(a.x), bounds.origin.y + px(a.y)));
            path.line_to(point(bounds.origin.x + px(b.x), bounds.origin.y + px(b.y)));
            if let Ok(path) = path.build() {
                window.paint_path(path, Hsla { a: OPACITY, ..Hsla::from(rgb(p.color)) });
            }
        }
    }
}
