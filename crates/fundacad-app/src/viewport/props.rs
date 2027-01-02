//! Props: simple bodies a picture stands on or before. They live beside the scene, never in it, so a pick, a
//! measurement, the mass, an export and the home picture know nothing of them.

#[cfg(test)]
#[path = "props_tests.rs"]
mod tests;

use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use fundacad_client::{Body, Doc};
use glam::{DQuat, DVec3, EulerRot, Vec3};
use gpui::Context;
use serde_json::{json, Map, Value};

use super::scene::{Scene, SceneBody};
use super::{clip, doc_list, lights, material, studio, Viewport};
use crate::i18n::{t, tr};

pub const KEY: &str = "renderProps";
const ID: &str = "prop-";
const SHEET: f64 = 2.0;
const ROUND: usize = 64;
const BEND: usize = 32;
/// What stands in for the model's box in an empty document, mm.
const ALONE: (Vec3, Vec3) = (Vec3::new(-50.0, -50.0, 0.0), Vec3::new(50.0, 50.0, 100.0));
pub(crate) const SIZE_MIN: f64 = 0.1;
pub(crate) const FARTHEST: f64 = 1e6;

type Box3 = (Vec3, Vec3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Box,
    Cylinder,
    Sphere,
    Backdrop,
}

impl Kind {
    const ALL: [(Kind, &'static str); 4] =
        [(Kind::Box, "box"), (Kind::Cylinder, "cylinder"), (Kind::Sphere, "sphere"), (Kind::Backdrop, "backdrop")];

    pub fn key(self) -> &'static str {
        Self::ALL.iter().find(|(k, _)| *k == self).expect("every kind is listed").1
    }

    fn name_key(self) -> &'static str {
        match self {
            Kind::Box => "feature.box",
            Kind::Cylinder => "feature.cylinder",
            Kind::Sphere => "feature.sphere",
            Kind::Backdrop => "prop.backdrop",
        }
    }
}

/// What the Insert menu offers, a shelf is a box that starts under the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Shelf,
    Backdrop,
    Box,
    Cylinder,
    Sphere,
}

impl Preset {
    /// Its words where a command stands alone, among those that make bodies.
    pub fn label_key(self) -> &'static str {
        match self {
            Preset::Shelf => "prop.shelf",
            Preset::Backdrop => "prop.backdrop",
            Preset::Box => "prop.box",
            Preset::Cylinder => "prop.cylinder",
            Preset::Sphere => "prop.sphere",
        }
    }

    fn name_key(self) -> &'static str {
        match self {
            Preset::Shelf => "prop.shelf",
            other => other.kind().name_key(),
        }
    }

    fn kind(self) -> Kind {
        match self {
            Preset::Shelf | Preset::Box => Kind::Box,
            Preset::Backdrop => Kind::Backdrop,
            Preset::Cylinder => Kind::Cylinder,
            Preset::Sphere => Kind::Sphere,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The middle of its box, mm.
    pub position: DVec3,
    /// Degrees about X, then Y, then Z.
    pub turn: DVec3,
    /// Its box before the turn, mm.
    pub size: DVec3,
    pub visible: bool,
}

fn vector(v: Option<&Value>) -> Option<DVec3> {
    let at = |i: usize| v?.get(i)?.as_f64().filter(|n| n.is_finite());
    Some(DVec3::new(at(0)?, at(1)?, at(2)?))
}

fn rounded(v: DVec3, per: f64) -> DVec3 {
    // Adding zero turns a negative zero into a plain one.
    (v * per).round() / per + DVec3::ZERO
}

impl Prop {
    fn from_json(v: &Value) -> Option<Self> {
        let kind = v.get("kind").and_then(Value::as_str)?;
        let size = vector(v.get("size"))?;
        Some(Prop {
            id: doc_list::id_of(v)?.into(),
            name: v.get("name").and_then(Value::as_str).unwrap_or_default().into(),
            kind: Kind::ALL.iter().find(|(_, k)| *k == kind)?.0,
            position: vector(v.get("position"))?,
            turn: vector(v.get("turn")).unwrap_or_default(),
            size: (size.min_element() > 0.0).then_some(size)?,
            visible: v.get("visible").and_then(Value::as_bool).unwrap_or(true),
        })
    }

    fn to_json(&self) -> Map<String, Value> {
        let list = |v: DVec3| json!(v.to_array());
        let mut out = Map::new();
        out.insert("id".into(), json!(self.id));
        out.insert("name".into(), json!(self.name));
        out.insert("kind".into(), json!(self.kind.key()));
        out.insert("position".into(), list(self.position));
        out.insert("turn".into(), list(self.turn));
        out.insert("size".into(), list(self.size));
        if !self.visible {
            out.insert("visible".into(), json!(false));
        }
        out
    }

    /// Its name, its kind's while it has none.
    pub fn label(&self) -> String {
        match self.name.as_str() {
            "" => t(self.kind.name_key()),
            name => name.into(),
        }
    }

    pub fn quat(&self) -> DQuat {
        let [x, y, z] = self.turn.to_array().map(f64::to_radians);
        DQuat::from_euler(EulerRot::ZYX, z, y, x)
    }

    /// The own axis of its size that lies nearest to the world's axis `k`.
    pub fn axis_along(&self, k: usize) -> usize {
        let own = self.quat().inverse() * DVec3::AXES[k];
        own.abs().max_position()
    }

    /// The prop slid, turned about its middle and sized by `factor` along the world's axes.
    pub fn posed(&self, shift: DVec3, turn: DQuat, factor: DVec3) -> Prop {
        let mut out = self.clone();
        out.position = rounded(self.position + shift, 1e3);
        if turn != DQuat::IDENTITY {
            let (z, y, x) = (turn * self.quat()).to_euler(EulerRot::ZYX);
            out.turn = rounded(DVec3::new(x, y, z).map(f64::to_degrees), 1e2);
        }
        let all = factor.x == factor.y && factor.y == factor.z;
        for k in 0..3 {
            let own = if all { k } else { self.axis_along(k) };
            out.size[own] *= factor[k];
        }
        out.size = rounded(out.size, 1e3).clamp(DVec3::splat(SIZE_MIN), DVec3::splat(FARTHEST));
        out
    }

    /// Whether the model can stand on it, so that no shadow floor is drawn in it.
    fn carries(&self) -> bool {
        matches!(self.kind, Kind::Box | Kind::Backdrop)
    }

    /// Its triangles at their place in the world.
    fn body(&self) -> Body {
        let mut m = Mesh::default();
        let half = self.size * 0.5;
        match self.kind {
            Kind::Box => m.cuboid(half),
            Kind::Cylinder => m.cylinder(half),
            Kind::Sphere => m.sphere(half),
            Kind::Backdrop => m.backdrop(self.size),
        }
        let (q, at) = (self.quat(), self.position);
        let flat = |v: Vec<DVec3>| v.into_iter().flat_map(|p| p.as_vec3().to_array()).collect::<Vec<f32>>();
        let faces = m.faces.last().map_or(0, |f| f + 1);
        Body {
            id: self.id.clone(),
            name: self.name.clone(),
            etag: format!("{} {} {} {}", self.kind.key(), self.position, self.turn, self.size),
            positions: flat(m.at.into_iter().map(|p| q * p + at).collect()),
            normals: Some(flat(m.normals.into_iter().map(|n| q * n).collect())),
            indices: (0..m.faces.len() as u32 * 3).collect(),
            face_ids: m.faces,
            face_owners: vec![None; faces as usize],
            ..Default::default()
        }
    }
}

/// Corners with a normal each, three to a triangle.
#[derive(Default)]
struct Mesh {
    at: Vec<DVec3>,
    normals: Vec<DVec3>,
    faces: Vec<u32>,
}

type Corner = (DVec3, DVec3);

impl Mesh {
    fn tri(&mut self, face: u32, corners: [Corner; 3]) {
        let [a, b, c] = corners.map(|c| c.0);
        let out = (b - a).cross(c - a);
        if out.length_squared() < 1e-18 {
            return;
        }
        let outward = out.dot(corners.iter().map(|c| c.1).sum()) >= 0.0;
        let [a, b, c] = corners;
        for (at, normal) in if outward { [a, b, c] } else { [a, c, b] } {
            self.at.push(at);
            self.normals.push(normal.normalize_or_zero());
        }
        self.faces.push(face);
    }

    fn quad(&mut self, face: u32, [a, b, c, d]: [Corner; 4]) {
        self.tri(face, [a, b, c]);
        self.tri(face, [a, c, d]);
    }

    fn flat(&mut self, face: u32, corners: [DVec3; 4], normal: DVec3) {
        self.quad(face, corners.map(|c| (c, normal)));
    }

    fn cuboid(&mut self, h: DVec3) {
        for k in 0..3 {
            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
            for (i, s) in [-1.0, 1.0].into_iter().enumerate() {
                let n = DVec3::AXES[k] * s;
                let (a, b) = (DVec3::AXES[u] * h[u], DVec3::AXES[v] * h[v]);
                let c = n * h[k];
                self.flat((k * 2 + i) as u32, [c - a - b, c + a - b, c + a + b, c - a + b], n);
            }
        }
    }

    fn cylinder(&mut self, h: DVec3) {
        let rim = |i: usize| {
            let (s, c) = (i as f64 / ROUND as f64 * TAU).sin_cos();
            (DVec3::new(c * h.x, s * h.y, 0.0), DVec3::new(c / h.x, s / h.y, 0.0))
        };
        let up = DVec3::Z * h.z;
        for i in 0..ROUND {
            let ((a, na), (b, nb)) = (rim(i), rim(i + 1));
            self.quad(0, [(a - up, na), (b - up, nb), (b + up, nb), (a + up, na)]);
        }
        for (face, s) in [(1, -1.0), (2, 1.0)] {
            let n = DVec3::Z * s;
            for i in 0..ROUND {
                self.tri(face, [(up * s, n), (rim(i).0 + up * s, n), (rim(i + 1).0 + up * s, n)]);
            }
        }
    }

    fn sphere(&mut self, h: DVec3) {
        let at = |i: usize, j: usize| {
            let (s, c) = (i as f64 / ROUND as f64 * TAU).sin_cos();
            let (up, out) = (j as f64 / BEND as f64 * std::f64::consts::PI - FRAC_PI_2).sin_cos();
            let n = DVec3::new(c * out, s * out, up);
            (n * h, n / h)
        };
        for i in 0..ROUND {
            for j in 0..BEND {
                self.quad(0, [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
    }

    /// A floor that bends up into a wall at +Y.
    fn backdrop(&mut self, size: DVec3) {
        let DVec3 { x: w, y: d, z: h } = size;
        let sheet = SHEET.min(d.min(h) * 0.25);
        let r = (d.min(h) - sheet) * 0.5;
        let (cy, cz) = (d * 0.5 - sheet - r, -h * 0.5 + sheet + r);
        let mut inner: Vec<Corner> = vec![(DVec3::new(0.0, -d * 0.5, -h * 0.5 + sheet), DVec3::Z)];
        for i in 0..=BEND {
            let (s, c) = (i as f64 / BEND as f64 * FRAC_PI_2).sin_cos();
            inner.push((DVec3::new(0.0, cy + r * s, cz - r * c), DVec3::new(0.0, -s, c)));
        }
        inner.push((DVec3::new(0.0, d * 0.5 - sheet, h * 0.5), -DVec3::Y));
        let outer: Vec<Corner> = inner.iter().map(|(p, n)| (*p - *n * sheet, -*n)).collect();
        let (left, right) = (-DVec3::X * w * 0.5, DVec3::X * w * 0.5);
        let on = |(p, n): Corner, side: DVec3| (p + side, n);
        for i in 1..inner.len() {
            for (face, l) in [(0, &inner), (1, &outer)] {
                let (a, b) = (l[i - 1], l[i]);
                self.quad(face, [on(a, left), on(a, right), on(b, right), on(b, left)]);
            }
        }
        for i in 1..inner.len() {
            let ring = [inner[i - 1].0, inner[i].0, outer[i].0, outer[i - 1].0];
            for (face, side) in [(2, left), (3, right)] {
                self.flat(face, ring.map(|p| p + side), side.normalize());
            }
        }
        for (face, i, n) in [(4, 0, -DVec3::Y), (5, inner.len() - 1, DVec3::Z)] {
            let (a, b) = (inner[i].0, outer[i].0);
            self.flat(face, [a + left, a + right, b + right, b + left], n);
        }
    }
}

/// The document's props in order, an entry that is not one left out.
pub fn props(doc: Option<&Doc>) -> Vec<Prop> {
    doc_list::entries(doc, KEY).filter_map(Prop::from_json).collect()
}

pub fn find(doc: Option<&Doc>, id: &str) -> Option<Prop> {
    doc_list::entries(doc, KEY).find(|v| doc_list::id_of(v) == Some(id)).and_then(Prop::from_json)
}

pub fn put(doc: &mut Doc, prop: &Prop) {
    doc_list::put(doc, KEY, prop.to_json(), &["visible"]);
}

pub fn set_visible(doc: &mut Doc, id: &str, visible: bool) {
    if let Some(p) = find(Some(&*doc), id) {
        put(doc, &Prop { visible, ..p });
    }
}

/// Names a prop, a blank name is no change.
pub fn rename(doc: &mut Doc, id: &str, name: &str) {
    if let Some(p) = find(Some(&*doc), id).filter(|_| !name.is_empty()) {
        put(doc, &Prop { name: name.into(), ..p });
    }
}

/// Takes the prop out with the material and the flags that stood under its id.
pub fn remove(doc: &mut Doc, id: &str) {
    doc_list::remove(doc, KEY, id);
    for key in [material::ASSIGN_KEY, lights::FLAGS_KEY] {
        let Some(map) = doc.get_mut(key).and_then(Value::as_object_mut) else { continue };
        if map.shift_remove(id).is_some() && map.is_empty() {
            doc.shift_remove(key);
        }
    }
}

pub fn remove_staged(doc: &mut Doc, lamps: &[String], props: &[String]) {
    lamps.iter().for_each(|id| lights::remove(doc, id));
    props.iter().for_each(|id| remove(doc, id));
}

fn nice(v: f64) -> f64 {
    let step = match v {
        v if v >= 100.0 => 10.0,
        v if v >= 20.0 => 5.0,
        _ => 1.0,
    };
    (v / step).round().max(1.0) * step
}

/// A new prop sized from the model, a backdrop open toward a camera at `yaw`. `beside` counts those beside the model, so
/// that several land side by side.
fn placed(preset: Preset, model: Option<Box3>, yaw: f32, beside: usize) -> (DVec3, DVec3, DVec3) {
    let (lo, hi) = model.map_or((ALONE.0.as_dvec3(), ALONE.1.as_dvec3()), |(l, h)| (l.as_dvec3(), h.as_dvec3()));
    let (middle, span) = ((lo + hi) * 0.5, hi - lo);
    let diagonal = span.length().max(1.0);
    let middle = rounded(middle, 10.0);
    let base = DVec3::new(middle.x, middle.y, lo.z);
    match preset {
        Preset::Shelf => {
            let wide = |v: f64| nice((v * 1.6).max(diagonal * 0.5));
            let size = DVec3::new(wide(span.x), wide(span.y), nice(diagonal * 0.05));
            (base - DVec3::Z * size.z * 0.5, DVec3::ZERO, size)
        }
        Preset::Backdrop => {
            let size = DVec3::new(nice(diagonal * 5.0), nice(diagonal * 3.5), nice(diagonal * 2.5));
            let sheet = SHEET.min(size.y.min(size.z) * 0.25);
            let turn = (f64::from(yaw) + FRAC_PI_2).to_degrees().round();
            let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
            (base + DVec3::Z * (size.z * 0.5 - sheet), DVec3::new(0.0, 0.0, turn), size)
        }
        Preset::Box | Preset::Cylinder | Preset::Sphere => {
            let size = DVec3::splat(nice(diagonal * 0.4));
            let out = ((span.x * 0.5 + size.x * (0.75 + 1.25 * beside as f64)) * 10.0).round() / 10.0;
            (rounded(base + DVec3::new(out, 0.0, size.z * 0.5), 1e3), DVec3::ZERO, size)
        }
    }
}

/// A prop as it is drawn.
pub struct Drawn {
    pub prop: Prop,
    pub body: SceneBody,
}

/// The props on screen, drawn after the model's bodies. Two are equal when nothing of them changed.
#[derive(Clone, Default)]
pub struct Shown {
    pub list: Arc<Vec<Arc<Drawn>>>,
    revision: u64,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.list.iter().map(|d| &d.prop)).finish()
    }
}

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
    }
}

impl Shown {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// One number for the model and the props together, the model's own while there are none.
    pub fn with(&self, model: u64) -> u64 {
        model.wrapping_add(self.revision.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    /// Takes over `next`, keeping the meshes of the props that stay as they are. True when something changed.
    pub(super) fn set(&mut self, next: Vec<Prop>) -> bool {
        static LAST: AtomicU64 = AtomicU64::new(0);
        if self.list.len() == next.len() && self.list.iter().zip(&next).all(|(a, b)| a.prop == *b) {
            return false;
        }
        let made = next.into_iter().map(|prop| match self.list.iter().find(|d| d.prop == prop) {
            Some(d) => d.clone(),
            None => Arc::new(Drawn { body: SceneBody::new(Arc::new(prop.body())), prop }),
        });
        let list: Vec<_> = made.collect();
        let revision = if list.is_empty() { 0 } else { LAST.fetch_add(1, Ordering::Relaxed) + 1 };
        *self = Shown { list: Arc::new(list), revision };
        true
    }

    pub fn bodies(&self) -> impl Iterator<Item = &SceneBody> {
        self.list.iter().map(|d| &d.body)
    }

    fn boxes(&self) -> impl Iterator<Item = (&Prop, Box3)> {
        self.list.iter().filter_map(|d| Some((&d.prop, d.body.extent?)))
    }

    /// The box shadows, reflections and the floor are fitted to: the model's, grown by what of the props lies near it,
    /// so that a wide backdrop does not coarsen them.
    pub fn around(&self, model: Option<Box3>) -> Option<Box3> {
        if self.is_empty() {
            return model;
        }
        let (lo, hi) = model.unwrap_or(ALONE);
        let reach = Vec3::splat((hi - lo).length());
        let near = self.boxes().map(|(_, (l, h))| (l.max(lo - reach), h.min(hi + reach)));
        let near: Vec<Box3> = near.filter(|(l, h)| l.cmple(*h).all()).collect();
        let all = model.into_iter().chain(near).reduce(|(a, b), (l, h)| (a.min(l), b.max(h)));
        all.or(Some(ALONE))
    }

    /// Whether the model stands on or in a prop wider than itself, where a shadow floor would only cut through it.
    pub fn carry(&self, model: Option<Box3>) -> bool {
        let (lo, hi) = model.unwrap_or(ALONE);
        let slack = (hi - lo).length() * 1e-3 + 0.01;
        self.boxes().filter(|(p, _)| p.carries()).any(|(_, (l, h))| {
            let wider = (0..2).all(|k| l[k] <= lo[k] + slack && h[k] >= hi[k] - slack);
            wider && l.z - slack <= lo.z && lo.z <= h.z + slack
        })
    }

    /// The prop the ray meets first and how far along it.
    fn hit(&self, origin: Vec3, dir: Vec3) -> Option<(usize, f32)> {
        let met = self.list.iter().enumerate().filter_map(|(i, d)| {
            let (lo, hi) = d.body.reach?;
            super::bvh::slab(origin, dir, dir.recip(), lo, hi)?;
            let b = &d.body;
            let hit = super::bvh::nearest_brute(&b.vertices, &b.indices, origin, dir, f32::INFINITY, &|_| true)?;
            Some((i, hit.t))
        });
        met.min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// The body drawn at `i`, the scene's or a prop's after them.
pub(super) fn body_at<'a>(scene: &'a Scene, props: &'a Shown, i: usize) -> Option<&'a SceneBody> {
    let after = i.checked_sub(scene.bodies.len());
    after.map_or_else(|| scene.bodies.get(i), |i| props.list.get(i).map(|d| &d.body))
}

impl Viewport {
    /// Whether props are drawn and picked at all.
    pub fn props_on(&self) -> bool {
        self.win.display.workspace == studio::Workspace::Render && self.sketch.is_none()
    }

    /// The ids of the document's props, whatever is shown of them.
    pub fn prop_ids(&self) -> Vec<String> {
        props(self.doc()).into_iter().map(|p| p.id).collect()
    }

    /// Follows the document with what is drawn of its props.
    pub(super) fn props_watch(&mut self) {
        let on = self.props_on();
        let now = if on { props(self.doc()) } else { Vec::new() };
        if self.prop.id.as_ref().is_some_and(|id| !now.iter().any(|p| p.id == *id)) {
            self.prop = Default::default();
            self.picking.revision += 1;
        }
        if self.win.props.set(now.into_iter().filter(|p| p.visible).collect()) {
            clip::set_props(self.win.props.boxes().map(|(_, b)| b).collect());
        }
    }

    /// The ids of what is drawn, in the order it is drawn.
    pub(super) fn drawn_ids(&self) -> impl Iterator<Item = &str> {
        let props = self.win.props.list.iter().map(|d| d.prop.id.as_str());
        self.scene.bodies.iter().map(|b| b.source.id.as_str()).chain(props)
    }

    /// The prop under the ray where it is nearer than the model.
    pub(super) fn prop_on_ray(&self, origin: Vec3, dir: Vec3) -> Option<usize> {
        let (i, far) = self.win.props.hit(origin, dir)?;
        let model = self.pick_ray(origin, dir).map(|h| (h.point - origin).dot(dir) / dir.length_squared());
        model.is_none_or(|m| far < m).then_some(i)
    }

    /// Adds a prop, in Render, where it can be seen.
    pub fn insert_prop(&mut self, preset: Preset, cx: &mut Context<Self>) {
        let n = doc_list::fresh_number(self.doc(), KEY, ID);
        let all = props(self.doc());
        let model = self.scene.aabb();
        let side = f64::from(model.map_or(ALONE.1.x, |m| m.1.x));
        let beside = all.iter().filter(|p| p.position.x > side).count();
        let (position, turn, size) = placed(preset, model, self.win.camera.yaw, beside);
        let name = t(preset.name_key());
        let taken = |name: &str| all.iter().any(|p| p.name == name);
        let name = (1..)
            .map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") })
            .find(|n| !taken(n))
            .expect("unbounded");
        let prop = Prop { id: format!("{ID}{n}"), name, kind: preset.kind(), position, turn, size, visible: true };
        let id = prop.id.clone();
        let edited = self.edit_step(
            None,
            Some(t("prop.insert")),
            move |d| {
                put(d, &prop);
                Ok(())
            },
            cx,
        );
        match edited {
            Ok(_) => self.select_prop(Some(id), cx),
            Err(why) => log::info!("the prop was not added: {why}"),
        }
    }

    pub fn edit_prop(&mut self, key: Option<String>, prop: Prop, label: String, cx: &mut Context<Self>) {
        if find(self.doc(), &prop.id).is_none_or(|old| old == prop) {
            return;
        }
        let edited = self.edit_step(
            key,
            Some(label),
            move |d| {
                put(d, &prop);
                Ok(())
            },
            cx,
        );
        if let Err(why) = edited {
            log::info!("the prop was not changed: {why}");
        }
    }

    /// Deletes the selected prop, false when none is selected.
    pub fn delete_selected_prop(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.prop.id.clone() else { return false };
        self.delete_staged(&[], &[id], cx);
        true
    }

    /// Deletes lights and props by id as one undo step.
    pub fn delete_staged(&mut self, lights: &[String], props: &[String], cx: &mut Context<Self>) {
        let label = match (lights.len(), props.len()) {
            (0, 0) => return,
            (_, 0) => return self.delete_lights(lights, cx),
            (0, _) => t("prop.delete"),
            (l, p) => tr!("items.undo.delete", n = l + p),
        };
        let gone = (lights.to_vec(), props.to_vec());
        let edited = self.edit_step(
            None,
            Some(label),
            move |d| {
                remove_staged(d, &gone.0, &gone.1);
                Ok(())
            },
            cx,
        );
        match edited {
            Ok(_) => {
                self.select_light(None, cx);
                self.select_prop(None, cx);
            }
            Err(why) => log::info!("the props were not deleted: {why}"),
        }
    }
}
