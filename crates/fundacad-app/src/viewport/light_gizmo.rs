//! Scene lights in the viewport: a small glyph at each light, the selected one dragged in the view plane. A moved
//! spot, area or sun light keeps aiming at the middle of the model.

#[cfg(test)]
#[path = "light_gizmo_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::{point, px, rgb, Context, Hsla, MouseButton, MouseMoveEvent, PathBuilder, Pixels, Point, Window};

use super::gizmo::{self, feel, free};
use super::lights::{self, Kind, Light};
use super::Viewport;
use crate::i18n::t;

/// How near a click has to land on a glyph, in px.
const HIT: f32 = 11.0;
const R: f32 = 6.0;
const AIM_PX: f32 = 34.0;

pub(super) struct LightDrag {
    id: String,
    grab: Vec2,
    plane: (Vec3, Vec3),
}

/// The nearest glyph within reach of `at`.
pub(super) fn pick(glyphs: &[(String, Vec2)], at: Vec2) -> Option<String> {
    glyphs
        .iter()
        .map(|(id, p)| (id, p.distance(at)))
        .filter(|(_, d)| *d <= HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id.clone())
}

/// `light` at `position`, a light that aims turned to look at `centre`.
pub(super) fn moved(light: &Light, position: Vec3, centre: Vec3) -> Light {
    let mut l = light.clone();
    l.position = position.to_array().map(f64::from);
    if l.kind != Kind::Point {
        let to = centre - position;
        if to.length() > 1e-6 {
            l.direction = lights::normalize(to.to_array().map(f64::from));
        }
    }
    l
}

/// The polylines of a light's glyph at `c`, `aim` the screen direction it shines, `scale` 1 at rest.
pub(super) fn glyph(kind: Kind, c: Vec2, aim: Vec2, scale: f32) -> Vec<Vec<Vec2>> {
    let r = R * scale;
    let ring = |r: f32| -> Vec<Vec2> {
        (0..=16).map(|i| c + Vec2::from_angle(i as f32 / 16.0 * std::f32::consts::TAU) * r).collect()
    };
    let rays = |inner: f32, outer: f32| -> Vec<Vec<Vec2>> {
        (0..8)
            .map(|i| {
                let d = Vec2::from_angle(i as f32 / 8.0 * std::f32::consts::TAU);
                vec![c + d * inner, c + d * outer]
            })
            .collect()
    };
    let dir = aim.try_normalize().unwrap_or(Vec2::Y);
    let side = dir.perp();
    let mut out = Vec::new();
    match kind {
        Kind::Point => {
            out.push(ring(r));
            out.extend(rays(r + 2.0, r + 5.0 * scale));
        }
        Kind::Spot => {
            out.push(ring(r * 0.7));
            let tip = c + dir * AIM_PX * scale;
            out.push(vec![c + side * r * 0.7, tip + side * r * 1.6]);
            out.push(vec![c - side * r * 0.7, tip - side * r * 1.6]);
            out.push(vec![tip + side * r * 1.6, tip - side * r * 1.6]);
        }
        Kind::Area => {
            let (a, b) = (dir * r, side * r);
            out.push(vec![c - a - b, c - a + b, c + a + b, c + a - b, c - a - b]);
            out.push(vec![c, c + dir * AIM_PX * scale]);
        }
        Kind::Sun => {
            out.push(ring(r * 0.8));
            out.extend(rays(r + 1.0, r + 4.0 * scale));
            out.push(vec![c + dir * (r + 5.0), c + dir * AIM_PX * scale]);
        }
    }
    out
}

fn stroke(window: &mut Window, pts: &[Vec2], width: f32, color: Hsla) {
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(point(px(pts[0].x), px(pts[0].y)));
    for v in &pts[1..] {
        b.line_to(point(px(v.x), px(v.y)));
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}

fn vec2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

fn world(p: [f64; 3]) -> Vec3 {
    Vec3::from_array(p.map(|x| x as f32))
}

impl Viewport {
    pub fn selected_light(&self) -> Option<&str> {
        self.light.as_deref()
    }

    /// Selects a light and drops any picked bodies, or clears the light selection with None.
    pub fn select_light(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if id.is_some() && !self.picking.selection.picks.is_empty() {
            self.picking.selection.picks.clear();
            self.picking.revision += 1;
        }
        if id.is_some() {
            self.select_prop(None, cx);
        }
        self.light = id;
        cx.notify();
    }

    /// The model's middle and half its diagonal, mm.
    pub(crate) fn model_centre(&self) -> (Vec3, f32) {
        match self.scene.aabb() {
            Some((lo, hi)) => ((lo + hi) * 0.5, ((hi - lo).length() * 0.5).max(10.0)),
            None => (Vec3::ZERO, 100.0),
        }
    }

    fn light_glyphs(&self) -> Vec<(String, Vec2)> {
        lights::lights(self.doc())
            .iter()
            .filter(|l| l.visible)
            .filter_map(|l| Some((l.id.clone(), vec2(self.to_screen(world(l.position))?))))
            .collect()
    }

    fn lights_usable(&self) -> bool {
        self.tool.is_none() && self.sketch.is_none() && self.session.is_some()
    }

    pub fn insert_light(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let doc = self.doc();
        let id = lights::fresh_id(doc);
        let n = lights::lights(doc).iter().filter(|l| l.kind == kind).count() + 1;
        let name = format!("{} {n}", t(kind.name_key()));
        let (centre, radius) = self.model_centre();
        let light = Light::placed(kind, &id, &name, centre.to_array().map(f64::from), f64::from(radius));
        let edited = self.edit_step(
            None,
            Some(t("light.insert")),
            move |d| {
                lights::put(d, &light);
                Ok(())
            },
            cx,
        );
        match edited {
            Ok(_) => self.select_light(Some(id), cx),
            Err(why) => log::info!("the light was not added: {why}"),
        }
    }

    pub fn edit_light(
        &mut self,
        id: &str,
        key: Option<String>,
        label: String,
        change: impl Fn(&mut Light) + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        let id = id.to_string();
        let edited = self.edit_step(
            key,
            Some(label),
            move |d| {
                let found = lights::lights(Some(&*d)).into_iter().find(|l| l.id == id);
                let mut l = found.ok_or_else(|| "no such light".to_string())?;
                change(&mut l);
                lights::put(d, &l);
                Ok(())
            },
            cx,
        );
        if let Err(why) = edited {
            log::info!("the light was not changed: {why}");
        }
    }

    /// Deletes the lights `ids` as one undo step.
    pub fn delete_lights(&mut self, ids: &[String], cx: &mut Context<Self>) {
        let gone = ids.to_vec();
        let edited = self.edit_step(
            None,
            Some(t("light.delete")),
            move |d| {
                gone.iter().for_each(|id| lights::remove(d, id));
                Ok(())
            },
            cx,
        );
        if edited.is_ok() && self.light.as_ref().is_some_and(|l| ids.contains(l)) {
            self.light = None;
            cx.notify();
        }
    }

    /// Deletes the selected light, false when none is selected.
    pub fn delete_selected_light(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.light.clone() else { return false };
        self.delete_lights(&[id], cx);
        true
    }

    pub(super) fn light_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if !self.lights_usable() {
            return false;
        }
        let at = vec2(position);
        let Some(id) = pick(&self.light_glyphs(), at) else { return false };
        let Some(light) = lights::lights(self.doc()).into_iter().find(|l| l.id == id) else { return false };
        let p = world(light.position);
        let forward = -self.win.camera.view().inverse().z_axis.truncate().normalize();
        let grab = self.to_screen(p).map_or(Vec2::ZERO, |s| at - vec2(s));
        self.light_drag = Some(LightDrag { id: id.clone(), grab, plane: (p, forward) });
        self.undo.close();
        self.select_light(Some(id), cx);
        true
    }

    pub(super) fn light_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &self.light_drag else { return false };
        if e.pressed_button != Some(MouseButton::Left) {
            self.light_release();
            return false;
        }
        let (id, (origin, normal)) = (drag.id.clone(), drag.plane);
        let target = e.position - point(px(drag.grab.x), px(drag.grab.y));
        let (o, d) = self.ray_at(target);
        let Some(now) = free::view_plane_point(o, d, origin, normal) else { return true };
        // As a body's free drag: on whole steps, Ctrl exactly under the cursor.
        let step = (!free::loose(&e.modifiers))
            .then(|| feel::step(gizmo::Kind::Move, self.world_per_px(origin).unwrap_or(0.1), false));
        let view = self.win.camera.view();
        let (right, up) = (view.row(0).truncate().normalize(), view.row(1).truncate().normalize());
        let now = origin + free::snapped_in_plane(now - origin, right, up, step);
        let (centre, _) = self.model_centre();
        let key = Some(format!("light:{id}:move"));
        self.edit_light(&id, key, t("light.move"), move |l| *l = moved(l, now, centre), cx);
        true
    }

    pub(super) fn light_release(&mut self) -> bool {
        let dragged = self.light_drag.take().is_some();
        if dragged {
            self.undo.close();
        }
        dragged
    }

    pub(super) fn paint_lights(&self, accent: u32, window: &mut Window) {
        let shown: Vec<_> = lights::lights(self.doc()).into_iter().filter(|l| l.visible).collect();
        if shown.is_empty() {
            return;
        }
        let (_, radius) = self.model_centre();
        for l in &shown {
            let p = world(l.position);
            let Some(c) = self.to_screen(p).map(vec2) else { continue };
            let ahead = self.to_screen(p + world(l.direction) * radius * 0.1).map(vec2);
            let aim = ahead.map_or(Vec2::Y, |a| a - c);
            let on = self.light.as_deref() == Some(l.id.as_str());
            let (scale, width, alpha) = if on { (1.3, 2.0, 1.0) } else { (1.0, 1.4, 0.6) };
            let color = Hsla::from(rgb(accent)).opacity(alpha);
            for line in glyph(l.kind, c, aim, scale) {
                stroke(window, &line, width, color);
            }
        }
    }
}
