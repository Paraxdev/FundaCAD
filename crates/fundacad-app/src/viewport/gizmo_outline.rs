//! toolOutline.ts: the volume a running Extrude sweeps, drawn over the opaque body, a full line where the body does
//! not hide it and a faint one through it.

use glam::{DVec3, Vec2};
use gpui::{Hsla, Window};
use serde_json::Value;

use super::{parts, Kind};
use crate::viewport::datums::draw;
use crate::viewport::renderer::DatumVertex;
use crate::viewport::sweep_outline::{area_rings, extrude_stations, sweep_polylines};
use crate::viewport::Viewport;

const OUTLINE_PX: f32 = 1.8;
const THROUGH_OPACITY: f32 = 0.35;
const THROUGH_OPACITY_CUT: f32 = 0.6;

impl Viewport {
    /// The outline's polylines and whether it draws as a cut, the same test that turns the depth arrow red.
    fn tool_outline(&mut self) -> Option<(Vec<Vec<DVec3>>, bool)> {
        let (kind, f, _) = self.gizmo_target()?;
        if kind != Kind::Extrude {
            return None;
        }
        let num = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let symmetric = f.get("symmetric").and_then(Value::as_bool).unwrap_or(false);
        let stations = extrude_stations(num("distance").abs(), num("taper"), symmetric);
        let (flip, cut) = parts::push_tone(kind, &f);
        let sign = if flip { -1.0 } else { 1.0 };
        let lines: Vec<Vec<DVec3>> = self
            .held_areas()
            .iter()
            .flat_map(|a| {
                let rings = area_rings(&a.plane, &a.outline, &a.holes);
                sweep_polylines(&rings, a.plane.n, a.plane.n * sign, &stations)
            })
            .collect();
        (!lines.is_empty()).then_some((lines, cut))
    }

    /// The depth tested pass, for the renderer's sketch triangles.
    pub(in crate::viewport) fn outline_triangles(&mut self, accent: u32, error: u32) -> Vec<DatumVertex> {
        let mut out = Vec::new();
        let Some((lines, cut)) = self.tool_outline() else { return out };
        let view = draw::View::new(&self.camera, self.bounds.size.height.as_f32());
        let color = draw::linear(if cut { error } else { accent }, 1.0);
        for l in &lines {
            for w in l.windows(2) {
                draw::line(&mut out, &view, w[0].as_vec3(), w[1].as_vec3(), OUTLINE_PX, color);
            }
        }
        out
    }

    /// The faint pass through the body, painted over the frame without a depth test.
    pub(in crate::viewport) fn paint_outline_through(&mut self, accent: Hsla, error: Hsla, window: &mut Window) {
        let Some((lines, cut)) = self.tool_outline() else { return };
        let color = if cut { error.opacity(THROUGH_OPACITY_CUT) } else { accent.opacity(THROUGH_OPACITY) };
        for l in &lines {
            let screen: Option<Vec<Vec2>> =
                l.iter().map(|p| self.to_screen(p.as_vec3()).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()))).collect();
            if let Some(pts) = screen {
                super::paint::shape(window, &pts, Some((OUTLINE_PX, 0.0)), color);
            }
        }
    }
}
