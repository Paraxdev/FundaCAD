//! Datum planes, axes and points and the curves in space drawn in the model's depth, the Origin planes once their eye
//! is on, and a click on a plane square taking it. The running datum feature and the selected planes are lit.

pub mod draw;
pub mod geom;

use std::sync::Arc;

use fundacad_client::Mesh as EngineMesh;
use glam::{DVec2, DVec3, Vec3};
use gpui::*;
use serde_json::Map;

use super::renderer::DatumVertex;
use super::Viewport;
use crate::selection::{Pick, PickKind};
use geom::Mark;

const PLANE: u32 = 0x7fb2ff;
const AXIS: u32 = 0xf5a524;
const POINT: u32 = 0xe5e7eb;
const CURVE: u32 = 0xa78bfa;
const LIT: u32 = 0x4bf9bc;

#[derive(Default)]
pub struct Datums {
    pub mesh: Option<Arc<EngineMesh>>,
}

impl Viewport {
    pub(super) fn datum_marks(&self) -> Vec<Mark> {
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        let mut marks = self.doc().map(|d| geom::marks(d, result)).unwrap_or_default();
        if let Some(face) = self.mirror_face_datum() {
            marks.retain(|m| m.id() != face);
        }
        if self.mirror_shows_all_planes() || self.datum_asks_plane() {
            return super::mirror::with_origin_planes(marks);
        }
        if let Some(lit) = self.picking.lit_plane.as_deref() {
            if !marks.iter().any(|m| m.id() == lit) {
                marks.extend(super::mirror::with_origin_planes(Vec::new()).into_iter().filter(|m| m.id() == lit));
            }
        }
        marks
    }

    pub(super) fn plane_of(&self, id: &str) -> Option<crate::sketch::Plane> {
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        crate::sketch::Plane::named(id).or_else(|| geom::plane_named(self.doc()?, result, id))
    }

    /// Half the side of a plane's square, from the size of the model.
    pub(super) fn datum_half(&self) -> f64 {
        self.scene.bounds().map_or(30.0, |(_, r)| (r as f64 * 0.6).max(10.0))
    }

    /// The plane square under `position` when it is nearer than the model there.
    /// The datum plane under the pointer at any depth, as drawn over the model while a sketch plane is picked.
    pub(super) fn datum_plane_under(&self, position: Point<Pixels>) -> Option<(String, crate::sketch::Plane)> {
        let (o, d) = self.ray_at(position);
        let marks = self.datum_marks();
        let half = self.datum_half();
        let cursor = DVec2::new(position.x.as_f32() as f64, position.y.as_f32() as f64);
        let thin = geom::edge_on_under(&marks, half, cursor, |p| self.on_screen(p));
        let (id, _) = thin.or_else(|| geom::plane_under(&marks, half, o, d))?;
        marks.iter().find_map(|m| match m {
            Mark::Plane { id: q, plane } if q == id => Some((id.to_string(), *plane)),
            _ => None,
        })
    }

    pub(super) fn plane_pick(&self, position: Point<Pixels>) -> Option<Pick> {
        let (o, d) = self.ray_at(position);
        let marks = self.datum_marks();
        let (id, t) = geom::plane_under(&marks, self.datum_half(), o, d)?;
        let model = self.pick_ray(o, d).map(|h| h.point.distance(o) as f64);
        model.is_none_or(|m| t < m).then(|| Pick::Plane { id: id.to_string() })
    }

    fn lit_datum(&self, id: &str) -> bool {
        let picked = |p: &Pick| matches!(p, Pick::Plane { id: q } if q == id);
        self.picking.selection.picks.iter().any(picked)
            || self.tool.as_ref().is_some_and(|t| t.feature == id)
            || self.arm_planes().iter().any(|q| q == id)
            || self.mirror_picked_plane() == Some(id)
            || self.mirror_hover_plane() == Some(id)
            || self.picking.lit_plane.as_deref() == Some(id)
            || self.sketch_ui.datum_hover.as_deref() == Some(id)
    }

    /// The planes the running feature's needed fields hold by name.
    fn arm_planes(&self) -> Vec<String> {
        let (Some(tool), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return Vec::new() };
        let mut out = Vec::new();
        if let Some(id) =
            crate::tools::feature(doc, &tool.feature).and_then(|f| f.get("planeId")).and_then(|p| p.as_str())
        {
            out.push(id.to_string());
        }
        let armed = tool.arm.filter(|a| *a == crate::tools::cutters::CUTTERS);
        let named =
            tool.need.iter().chain(&armed).flat_map(|t| crate::tools::entries(doc, &tool.feature, t.field)).filter_map(
                |e| e.get("plane").and_then(|p| p.as_str()).map(str::to_string).or(e.as_str().map(str::to_string)),
            );
        out.extend(named);
        out
    }

    /// The datum marks as triangles, and whether they go over the model: FundaCAD 1 tests them against it except
    /// while a plane is being picked. The plane squares come first, the count of their vertices second: FundaCAD 1
    /// gives them renderOrder -1 and the points and axes 3, so in x-ray the faces blend over the planes and under the
    /// rest.
    pub(super) fn datum_triangles(&self) -> (Vec<DatumVertex>, usize, bool) {
        let mut out = Vec::new();
        let mut rest = Vec::new();
        let mut marks = self.datum_marks();
        marks.extend(self.datum_ghost());
        let on_top = self.sketch_ui.picking
            || self.section_aiming()
            || self.datum_asks_plane()
            || self.tool.as_ref().and_then(|t| t.arm).is_some_and(|a| a.kind == PickKind::Plane);
        if marks.is_empty() {
            return (out, 0, on_top);
        }
        let half = self.datum_half();
        let picked = self.win.select.unwrap_or(LIT);
        let view = draw::View::new(&self.win.camera, self.win.bounds.size.height.as_f32());
        for m in &marks {
            let lit = self.lit_datum(m.id());
            match m {
                Mark::Plane { plane, .. } => {
                    let c = geom::square(half).map(|q| plane.to_3d(q).as_vec3());
                    let color = if lit { picked } else { PLANE };
                    draw::quad(&mut out, c, draw::linear(color, if lit { 0.22 } else { 0.1 }));
                    let (width, edge) = (if lit { 2.0 } else { 1.0 }, draw::linear(color, 0.8));
                    // originTiles.ts draws the rim after the bodies (renderOrder 952) and the fill before them.
                    for i in 0..4 {
                        draw::line(&mut rest, &view, c[i], c[(i + 1) % 4], width, edge);
                    }
                }
                Mark::Axis { origin, dir, .. } => {
                    let (a, b) = ((*origin - *dir * half).as_vec3(), (*origin + *dir * half).as_vec3());
                    let color = draw::linear(if lit { picked } else { AXIS }, 0.9);
                    draw::dashed(&mut rest, &view, a, b, if lit { 2.5 } else { 1.5 }, 8.0, 4.0, color);
                }
                Mark::Point { at, .. } => {
                    let color = draw::linear(if lit { picked } else { POINT }, 0.95);
                    draw::disc(&mut rest, &view, at.as_vec3(), if lit { 5.0 } else { 3.5 }, color);
                }
                Mark::Curve { lines, .. } => {
                    let color = draw::linear(if lit { LIT } else { CURVE }, 0.95);
                    for line in lines {
                        let line: Vec<Vec3> = line.iter().map(DVec3::as_vec3).collect();
                        draw::path(&mut rest, &view, &line, if lit { 3.0 } else { 2.0 }, None, color);
                    }
                }
            }
        }
        let planes = out.len();
        out.append(&mut rest);
        (out, planes, on_top)
    }
}
