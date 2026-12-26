//! toolOutline.ts: the volume a running Extrude or Press/Pull sweeps, drawn over the opaque body, a full line where
//! the body does not hide it and a faint dashed one through it.

use glam::{DVec3, Vec2, Vec3};
use gpui::{Hsla, Window};
use serde_json::Value;

use super::Kind;
use crate::selection::Pick;
use crate::viewport::datums::draw;
use crate::viewport::pick_color;
use crate::viewport::renderer::DatumVertex;
use crate::viewport::sweep_outline::{
    area_rings, draws_as_cut, extrude_stations, flat_face_rings, push_polylines, sweep_polylines, Ring,
};
use crate::viewport::Viewport;

const OUTLINE_PX: f32 = 1.8;
const THROUGH_OPACITY: f32 = 0.35;
const THROUGH_OPACITY_CUT: f32 = 0.6;
const THROUGH_DASH_PX: f32 = 6.0;
/// The push and taper handles' opacity while the body hides their root, so a cut's far end does not read as on top.
pub const HIDDEN_HANDLE_OPACITY: f32 = 0.45;

pub struct Drawn {
    lines: Vec<Vec<DVec3>>,
    color: u32,
    cut: bool,
}

fn face_selectors(f: &Value) -> Vec<Value> {
    match f.get("face") {
        Some(Value::Array(a)) => a.clone(),
        Some(one) if !one.is_null() => vec![one.clone()],
        _ => Vec::new(),
    }
}

impl Viewport {
    /// Reads the rings of every face of the press-pull `f` not read yet. Called before an edit adds a face, while the
    /// mesh still shows it where the selector's point says.
    pub(in crate::viewport) fn push_rings_take(&mut self, f: &Value) {
        if f.get("type").and_then(Value::as_str) != Some("press-pull") {
            return;
        }
        let normal = self.gizmo.normal;
        for s in face_selectors(f) {
            if !self.gizmo.push_rings.iter().any(|(k, _)| *k == s) {
                let rings = self.face_rings(&s, normal);
                self.gizmo.push_rings.push((s, rings));
            }
        }
    }

    pub(in crate::viewport) fn face_rings(&self, selector: &Value, push: Vec3) -> Option<Vec<Ring>> {
        let Some(Pick::Face { body, face, .. }) = crate::viewport::resolve::resolve(&self.scene, &[], selector) else {
            return None;
        };
        let bi = self.scene.body_index(&body)?;
        let b = &self.scene.bodies[bi];
        let lines = self.picking.lines().get(bi)?;
        let at = |i: u32| b.vertices[i as usize].position();
        let tris: Vec<[Vec3; 3]> = b
            .indices
            .chunks_exact(3)
            .filter(|t| b.vertices[t[0] as usize].face == face)
            .map(|t| [at(t[0]), at(t[1]), at(t[2])])
            .collect();
        let normals: Vec<Vec3> = b.vertices.iter().filter(|v| v.face == face).map(|v| v.normal()).collect();
        flat_face_rings(&tris, &normals, lines, push, crate::viewport::blend_chain::join_tol(self.scene.aabb()))
    }

    fn tool_outline(&mut self) -> Option<(Vec<Vec<DVec3>>, bool)> {
        let (kind, f, _) = self.gizmo_target()?;
        let pinned = self.tool.as_ref().is_some_and(|t| t.pinned);
        let lines: Vec<Vec<DVec3>> = match kind {
            Kind::Extrude => {
                let num = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let symmetric = f.get("symmetric").and_then(Value::as_bool).unwrap_or(false);
                let stations = extrude_stations(num("distance").abs(), num("taper"), symmetric);
                let sign = if num("distance") < 0.0 { -1.0 } else { 1.0 };
                self.held_areas()
                    .iter()
                    .flat_map(|a| {
                        let rings = area_rings(&a.plane, &a.outline, &a.holes);
                        sweep_polylines(&rings, a.plane.n, a.plane.n * sign, &stations)
                    })
                    .collect()
            }
            Kind::OffsetFace if f.get("type").and_then(Value::as_str) == Some("press-pull") => {
                let mut rings = Vec::new();
                for s in face_selectors(&f) {
                    let (_, own) = self.gizmo.push_rings.iter().find(|(k, _)| *k == s)?;
                    rings.extend(own.clone()?);
                }
                push_polylines(&f, &rings, self.gizmo.normal.as_dvec3())
            }
            _ => return None,
        };
        (!lines.is_empty()).then_some((lines, draws_as_cut(&f, pinned)))
    }

    /// The depth tested pass, for the renderer's sketch triangles. Keeps what it drew for the through pass.
    pub(in crate::viewport) fn outline_triangles(&mut self, accent: u32, error: u32) -> Vec<DatumVertex> {
        let mut out = Vec::new();
        let [r, g, b] = self.win.background;
        let ground = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        self.gizmo.outline = self.tool_outline().map(|(lines, cut)| Drawn {
            lines,
            color: if cut { error } else { pick_color::edge_select(accent, ground) },
            cut,
        });
        let Some(drawn) = self.gizmo.outline.as_ref() else { return out };
        let view = draw::View::new(&self.win.camera, self.win.bounds.size.height.as_f32());
        let color = draw::linear(drawn.color, 1.0);
        for l in &drawn.lines {
            for w in l.windows(2) {
                draw::line(&mut out, &view, w[0].as_vec3(), w[1].as_vec3(), OUTLINE_PX, color);
            }
        }
        out
    }

    /// Whether the body stands between the eye and `p`.
    pub(in crate::viewport) fn hidden_by_model(&self, p: Vec3) -> bool {
        let Some(at) = self.to_screen(p) else { return false };
        let (o, d) = self.ray_at(at);
        let Some(hit) = self.pick_ray(o, d) else { return false };
        // A few pixels too, so a point on a tessellated curved face is not hidden by its own facet.
        let slack = (self.radius.max(1.0) * 1e-3).max(self.world_per_px(p).unwrap_or(0.0) * 3.0);
        self.win.camera.depth(hit.point) < self.win.camera.depth(p) - slack
    }

    /// The faint dashed pass through the body, painted over the frame without a depth test. Over the solid front pass
    /// the dashes vanish, so only the hidden stretches read as dashed.
    pub(in crate::viewport) fn paint_outline_through(&mut self, window: &mut Window) {
        let Some(drawn) = self.gizmo.outline.as_ref() else { return };
        let opacity = if drawn.cut { THROUGH_OPACITY_CUT } else { THROUGH_OPACITY };
        let color = Hsla::from(gpui::rgb(drawn.color)).opacity(opacity);
        for l in &drawn.lines {
            let screen: Option<Vec<Vec2>> =
                l.iter().map(|p| self.to_screen(p.as_vec3()).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()))).collect();
            if let Some(pts) = screen {
                super::paint::shape(window, &pts, Some((OUTLINE_PX, THROUGH_DASH_PX)), color);
            }
        }
    }
}
