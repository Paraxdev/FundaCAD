//! Starting a sketch: a selected flat face or a view square to a side opens it at once, otherwise FC1's origin
//! tiles are drawn and picked on screen.

#[cfg(test)]
#[path = "sketch_start_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec3};
use gpui::*;
use serde_json::{json, Value};

use super::datums::draw::{self, View};
use super::ground::glyph_scale;
use super::origin_tiles::{self as tiles, PlaneOnScreen, TileState};
use super::renderer::DatumVertex;
use super::round_face::{self as rf, Round};
use super::Viewport;
use crate::prefs::label_size;
use crate::selection::Pick;
use crate::sketch::Plane;

/// Where a press during the plane pick lands.
#[derive(Debug, PartialEq)]
pub(super) enum Target {
    Tile(Plane, Value),
    Datum(String, Plane, Value),
    Face(Plane, Value),
    /// A body face that implies no plane: the press stays in the pick and does not reach a plane behind it.
    Refused,
}

impl Target {
    pub(super) fn spec(self) -> Option<Value> {
        match self {
            Target::Tile(_, v) | Target::Datum(_, _, v) | Target::Face(_, v) => Some(v),
            Target::Refused => None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Route {
    Selected(Value),
    Snapped(Value),
    Pick,
}

/// FC1's tangentPlaneOnCylinder: the origin pushed out to the true surface, the normal facing as the mesh does, X
/// along the axis. None on the axis or for a sphere.
pub(super) fn tangent_plane(round: Round, at: DVec3, facing: DVec3) -> Option<Plane> {
    let Round::Cylinder { axis, radius, .. } = round else { return None };
    let hub = rf::hub(round, at);
    // The foot on the axis carries rounding, so a point within a nanometre of the axis counts as on it.
    let radial = (at - hub).try_normalize().filter(|_| at.distance(hub) > 1e-6)?;
    let n = if radial.dot(facing) < 0.0 { -radial } else { radial };
    let origin = hub + radial * radius;
    Some(Plane { origin, u: axis, v: n.cross(axis), n })
}

impl Viewport {
    fn model_diagonal(&self) -> Option<f32> {
        (!self.scene.bodies.is_empty()).then_some(self.radius * 2.0)
    }

    /// World units per tile pixel at the origin, None when the view gives no usable size.
    pub(super) fn tile_unit(&self) -> Option<f32> {
        let view = View::new(&self.win.camera, self.win.bounds.size.height.as_f32());
        let per_px = view.px(Vec3::ZERO);
        (per_px.is_finite() && per_px > 0.0).then(|| {
            per_px * glyph_scale(tiles::TILE_SIZE_PX as f32, self.model_diagonal(), per_px, tiles::MIN_TILE_SCALE)
        })
    }

    pub(super) fn tile_hovered(&self) -> Option<usize> {
        let name = self.sketch_ui.plane_hover.as_ref()?.1.as_str()?;
        tiles::NAMES.iter().position(|n| *n == name)
    }

    /// The tiles as two triangle lists like the triad's: the ghost drawn over the model at `GHOST_SHARE` of the fill,
    /// and the fill and rim tested against the model's depth.
    pub(super) fn tile_triangles(&self) -> [Vec<DatumVertex>; 2] {
        let Some(unit) = self.tile_unit() else { return Default::default() };
        let ink = self.sketch_ui.tile_ink.unwrap_or(tiles::NOIR_TEXT);
        let states = tiles::tile_states(self.tile_hovered());
        let outer = tiles::tile_outline(tiles::CORNER_SEGMENTS, 0.0);
        let inner = tiles::tile_outline(tiles::CORNER_SEGMENTS, tiles::RIM_PX);
        let (mut ghost, mut solid) = (Vec::new(), Vec::new());
        for plane in 0..3 {
            let p = tiles::tile_pose(plane);
            let w = |q: DVec2| ((p.centre + p.u * q.x + p.v * q.y) * unit as f64).as_vec3();
            let look = states[plane].look();
            let colour = tiles::tile_colour(plane);
            let centre = w(DVec2::ZERO);
            let n = outer.len();
            for i in 0..n {
                let (a, b) = (w(outer[i]), w(outer[(i + 1) % n]));
                draw::tri(&mut ghost, [centre, a, b], draw::linear(colour, look.fill * tiles::GHOST_SHARE));
                draw::tri(&mut solid, [centre, a, b], draw::linear(colour, look.fill));
            }
            let rim = draw::linear(tiles::rim_colour(plane, ink), look.rim);
            for i in 0..n {
                let j = (i + 1) % n;
                draw::quad(&mut solid, [w(outer[i]), w(outer[j]), w(inner[j]), w(inner[i])], rim);
            }
        }
        [ghost, solid]
    }

    pub(super) fn on_screen(&self, p: DVec3) -> Option<DVec2> {
        let s = self.to_screen(p.as_vec3())?;
        Some(DVec2::new(s.x.as_f32() as f64, s.y.as_f32() as f64))
    }

    fn tiles_on_screen(&self) -> Option<(Vec<PlaneOnScreen>, [Option<DVec2>; 3])> {
        let unit = self.tile_unit()? as f64;
        let parallel = self.win.camera.ortho_now();
        let eye = self.win.camera.eye().as_dvec3();
        let eye = if parallel { eye - self.win.camera.target.as_dvec3() } else { eye };
        let on = tiles::tiles_on_screen(unit, eye, parallel, |p| self.on_screen(p))?;
        let labels = tiles::place_labels(&on, tiles::label_box());
        Some((on, labels))
    }

    fn origin_tile_at(&self, position: Point<Pixels>) -> Option<(Plane, Value)> {
        let (on, labels) = self.tiles_on_screen()?;
        let p = DVec2::new(position.x.as_f32() as f64, position.y.as_f32() as f64);
        let hit = tiles::pick_plane_on_screen(&on, &labels, p, tiles::HIT_MIN_PX, tiles::label_box())?;
        let name = tiles::NAMES[hit.plane];
        Some((Plane::named(name)?, json!(name)))
    }

    /// FC1's pickPlaneTarget with the planes on top: a tile, a datum plane, else the face under the pointer.
    pub(super) fn sketch_target(&self, position: Point<Pixels>) -> Option<Target> {
        if let Some((p, v)) = self.origin_tile_at(position) {
            return Some(Target::Tile(p, v));
        }
        if let Some((id, p)) = self.datum_plane_under(position) {
            let v = if Plane::named(&id).is_some() { json!(id) } else { p.spec() };
            return Some(Target::Datum(id, p, v));
        }
        let (o, d) = self.ray_at(position);
        let hit = self.pick_ray(o, d)?;
        if let Some((p, v)) = self.face_plane_at(position) {
            return Some(Target::Face(p, v));
        }
        let body = &self.scene.bodies[hit.body];
        let (points, normals): (Vec<DVec3>, Vec<DVec3>) = body
            .vertices
            .iter()
            .filter(|v| v.face == hit.face)
            .map(|v| (v.position().as_dvec3(), v.normal().as_dvec3()))
            .unzip();
        let tangent = rf::fit(&points, &normals)
            .and_then(|f| tangent_plane(f.round, hit.point.as_dvec3(), hit.normal.as_dvec3()));
        Some(tangent.map_or(Target::Refused, |p| Target::Face(p, p.spec())))
    }

    /// What a sketch on `pick` stores, None where it implies no plane.
    pub(super) fn pick_spec(&self, pick: &Pick) -> Option<Value> {
        match pick {
            Pick::Plane { id } if Plane::named(id).is_some() => Some(json!(id)),
            Pick::Plane { id } => self.plane_of(id).map(|p| p.spec()),
            Pick::Face { .. } => self.face_spec(pick),
            _ => None,
        }
    }

    /// What a press on the History row of step `id` picks.
    pub fn step_pick(&self, id: &str) -> Option<Pick> {
        match crate::tools::feature(self.doc()?, id)?.get("type")?.as_str()? {
            "datumPlane" => Some(Pick::Plane { id: id.into() }),
            "sketch" => Some(Pick::Sketch { feature: id.into() }),
            _ => None,
        }
    }

    /// A row of Items, Geometry or History while a sketch waits for its plane, true when it took the click.
    pub fn sketch_take_row(&mut self, pick: Option<&Pick>, cx: &mut Context<Self>) -> bool {
        if !self.sketch_ui.picking {
            return false;
        }
        match pick.and_then(|p| self.pick_spec(p)) {
            Some(spec) => {
                self.light(None, cx);
                self.clear_selection(cx);
                self.new_sketch(spec, cx);
            }
            None => self.refuse_row(pick, cx),
        }
        true
    }

    /// Lights plane `id` while the pointer is on its row and a sketch waits for its plane.
    pub fn sketch_row_hover(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let lights = on && self.sketch_ui.picking && self.plane_of(id).is_some();
        if lights || self.picking.lit_plane.as_deref() == Some(id) {
            self.light(lights.then(|| Pick::Plane { id: id.into() }), cx);
        }
    }

    pub(super) fn sketch_route(&self) -> Route {
        if let Some(spec) = self.selected_face_plane() {
            return Route::Selected(spec);
        }
        self.snapped_sketch_plane().map_or(Route::Pick, Route::Snapped)
    }

    /// Lights what a press here takes: a face through the viewport's own face hover, a tile or datum by its own look.
    pub(super) fn pick_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let target = self.sketch_target(position);
        let ui = &mut self.sketch_ui;
        ui.refused = target == Some(Target::Refused);
        ui.plane_hover = match &target {
            Some(Target::Tile(p, v)) => Some((*p, v.clone())),
            _ => None,
        };
        ui.datum_hover = match &target {
            Some(Target::Datum(id, ..)) => Some(id.clone()),
            _ => None,
        };
        if matches!(target, Some(Target::Face(..))) {
            self.hover_at(position, cx);
        } else {
            self.hover = None;
        }
        cx.notify();
    }

    pub(super) fn end_plane_pick(&mut self) {
        let ui = &mut self.sketch_ui;
        ui.picking = false;
        ui.armed = None;
        ui.plane_hover = None;
        ui.refused = false;
        ui.datum_hover = None;
        self.hover = None;
    }

    /// The origin plane a view square to a side sketches on, the normal toward the eye.
    pub(super) fn snapped_sketch_plane(&self) -> Option<Value> {
        let cam = self.win.motion.heading().unwrap_or(&self.win.camera);
        let normal = tiles::snapped_normal((cam.eye() - cam.target).as_dvec3())?;
        let right = cam.view().row(0).truncate().as_dvec3();
        Some(tiles::snapped_spec(normal, right))
    }

    /// The plane names, drawn over everything as FC1's sprites are.
    pub(super) fn tile_labels(&self, ink: Hsla) -> Option<AnyElement> {
        let (on, labels) = self.tiles_on_screen()?;
        let states = tiles::tile_states(self.tile_hovered());
        let label = tiles::label_box();
        let origin = self.win.bounds.origin;
        let tile_ink = self.sketch_ui.tile_ink.unwrap_or(tiles::NOIR_TEXT);
        let mut layer = div().absolute().top_0().left_0().size_full();
        for t in &on {
            let Some(at) = labels[t.plane] else { continue };
            let state = states[t.plane];
            let grow = if state == TileState::Hot { tiles::LABEL_HOT_SCALE } else { 1.0 };
            // The hovered name takes its rim's colour, the only colour left of a tile seen edge on.
            let mut colour: Hsla =
                if state == TileState::Hot { rgb(tiles::rim_colour(t.plane, tile_ink)).into() } else { ink };
            colour.a = state.look().label;
            let (w, h) = (label.x as f32 * grow, label.y as f32 * grow);
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(at.x as f32 - w / 2.0) - origin.x)
                    .top(px(at.y as f32 - h / 2.0) - origin.y)
                    .w(px(w))
                    .h(px(h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(label_size::font(tiles::LABEL_FONT_PX) * grow)
                    .font_weight(FontWeight::BOLD)
                    .text_color(colour)
                    .child(tiles::NAMES[t.plane]),
            );
        }
        Some(layer.into_any_element())
    }
}
