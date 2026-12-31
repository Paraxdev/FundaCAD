//! The views saved with the document under `renderCameras`: where the camera stands, its lens and the picture's size.
//! Going to one lends its lens to Render, the lens and projection of the settings come back on the way out.

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;

use std::f32::consts::{PI, TAU};

use fundacad_client::Doc;
use glam::Vec3;
use gpui::Context;
use serde_json::{json, Value};

use super::camera::{self, Camera, PITCH_LIMIT};
use super::display::{self, straight_on, Projection};
use super::picture_frame::{self, Size};
use super::{clip, Viewport};

pub const KEY: &str = "renderCameras";
/// Longest name kept, in letters.
const MAX_NAME: usize = 60;
/// The largest difference that still counts as the same view, of an angle in radians and of the distance.
const SAME: f32 = 1e-3;
/// A whole degree is what the field of view slider steps by.
const SAME_FOV: f32 = 0.05;

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: String,
    pub name: String,
    pub camera: Camera,
    /// Vertical degrees.
    pub fov: f32,
    pub projection: Projection,
    /// None for a picture in the view's own shape.
    pub picture: Option<Size>,
}

fn id_of(v: &Value) -> Option<&str> {
    v.get("id").and_then(Value::as_str)
}

fn rounded(v: f32) -> f64 {
    (f64::from(v) * 1e6).round() / 1e6
}

impl Saved {
    fn to_json(&self) -> Value {
        let c = &self.camera;
        let mut v = json!({
            "id": self.id,
            "name": self.name,
            "target": c.target.to_array().map(rounded),
            "yaw": rounded(c.yaw),
            "pitch": rounded(c.pitch),
            "distance": rounded(c.distance),
            "fov": rounded(self.fov),
            "projection": self.projection.id(),
        });
        if let Some((w, h)) = self.picture {
            v["picture"] = json!([w, h]);
        }
        v
    }

    fn from_json(v: &Value) -> Option<Saved> {
        let num = |v: &Value| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
        let get = |k: &str| v.get(k).and_then(num);
        let target: Vec<f32> = v.get("target")?.as_array()?.iter().filter_map(num).collect();
        let &[x, y, z] = target.as_slice() else { return None };
        let projection = v.get("projection").and_then(Value::as_str);
        Some(Saved {
            id: id_of(v)?.to_string(),
            name: v.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
            camera: Camera {
                target: Vec3::new(x, y, z),
                yaw: get("yaw")?,
                pitch: get("pitch")?.clamp(-PITCH_LIMIT, PITCH_LIMIT),
                distance: get("distance").filter(|d| *d > 0.0)?,
            },
            fov: camera::as_fov(v.get("fov").and_then(Value::as_f64)),
            projection: Projection::ALL.into_iter().find(|p| Some(p.id()) == projection).unwrap_or_default(),
            picture: v
                .get("picture")
                .and_then(|p| serde_json::from_value(p.clone()).ok())
                .and_then(|p| picture_frame::held(Some(p))),
        })
    }

    /// The camera a visit goes to, as far out as this model allows.
    fn reached(&self) -> Camera {
        Camera { distance: clip::clamp_distance(self.camera.distance), ..self.camera.clone() }
    }

    /// Whether `now`, seen through a lens of `fov` degrees in `projection`, shows what a visit shows.
    fn shows(&self, now: &Camera, fov: f32, projection: Projection) -> bool {
        let to = self.reached();
        let turned = (to.yaw - now.yaw + PI).rem_euclid(TAU) - PI;
        if turned.abs() > SAME
            || (to.pitch - now.pitch).abs() > SAME
            || (self.fov - fov).abs() > SAME_FOV
            || self.projection != projection
        {
            return false;
        }
        let near = to.distance * SAME;
        let flat = projection == Projection::Ortho || projection == Projection::Auto && straight_on(&to);
        if !flat {
            return to.eye().distance(now.eye()) <= near;
        }
        // The target slides along the view axis without changing an orthographic picture.
        let axis = (to.eye() - to.target).normalize_or_zero();
        let off = now.target - to.target;
        (off - axis * off.dot(axis)).length() <= near && (to.distance - now.distance).abs() <= near
    }
}

/// The document's saved views in order, an entry this version cannot read left out.
pub fn saved(doc: Option<&Doc>) -> Vec<Saved> {
    let list = doc.and_then(|d| d.get(KEY)).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Saved::from_json).collect()
}

/// The lowest number no entry has as its id yet, which names it too.
fn fresh_number(doc: Option<&Doc>) -> usize {
    let list = doc.and_then(|d| d.get(KEY)).and_then(Value::as_array);
    let have: Vec<&str> = list.into_iter().flatten().filter_map(id_of).collect();
    (1..).find(|n| !have.contains(&numbered(*n).as_str())).expect("unbounded")
}

fn numbered(n: usize) -> String {
    format!("camera-{n}")
}

/// Writes `view` over the one with its id, or adds it at the end.
fn put(doc: &mut Doc, view: &Saved) {
    if !doc.get(KEY).is_some_and(Value::is_array) {
        doc.insert(KEY.into(), Value::Array(vec![]));
    }
    let list = doc.get_mut(KEY).and_then(Value::as_array_mut).expect("just written");
    let Value::Object(fresh) = view.to_json() else { unreachable!("a view is an object") };
    match list.iter_mut().find(|v| id_of(v) == Some(&view.id)) {
        // Keys this build does not know, written by a newer one, stay.
        Some(Value::Object(old)) => {
            old.shift_remove("picture");
            old.extend(fresh);
        }
        _ => list.push(Value::Object(fresh)),
    }
}

fn rename(doc: &mut Doc, id: &str, name: &str) {
    let list = doc.get_mut(KEY).and_then(Value::as_array_mut);
    if let Some(v) = list.into_iter().flatten().find(|v| id_of(v) == Some(id)) {
        v["name"] = json!(name);
    }
}

fn remove(doc: &mut Doc, id: &str) {
    let Some(list) = doc.get_mut(KEY).and_then(Value::as_array_mut) else { return };
    list.retain(|v| id_of(v) != Some(id));
    if list.is_empty() {
        doc.shift_remove(KEY);
    }
}

/// `typed` as a view's name, None when nothing is left of it.
pub fn as_name(typed: &str) -> Option<String> {
    let name: String = typed.trim().chars().take(MAX_NAME).collect();
    (!name.is_empty()).then_some(name)
}

impl Viewport {
    pub fn saved_cameras(&self) -> Vec<Saved> {
        saved(self.doc())
    }

    /// The view on screen, or the one a flight is on its way to, as a saved one.
    fn view_now(&self, id: String, name: String) -> Saved {
        Saved {
            id,
            name,
            camera: self.heading_camera(),
            fov: camera::fov_y().to_degrees(),
            projection: self.win.display.projection,
            picture: picture_frame::wanted(),
        }
    }

    /// The saved views that show what is on screen.
    pub fn cameras_shown(&self) -> Vec<String> {
        let now = self.view_now(String::new(), String::new());
        let same = |s: &Saved| s.shows(&now.camera, now.fov, now.projection) && s.picture == now.picture;
        self.saved_cameras().into_iter().filter(same).map(|s| s.id).collect()
    }

    fn edit_cameras(
        &mut self,
        label: &str,
        f: impl Fn(&mut Doc) + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let edit = move |d: &mut Doc| {
            f(d);
            Ok(())
        };
        self.edit_step(None, Some(crate::i18n::t(label)), edit, cx).map(|_| ())
    }

    /// Saves the view on screen under the next free name.
    pub fn save_camera(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let n = fresh_number(self.doc());
        let name = crate::i18n::tr!("render.cameras.named", n = n);
        let view = self.view_now(numbered(n), name);
        self.edit_cameras("render.cameras.save", move |d| put(d, &view), cx)
    }

    /// Puts the view on screen in the place of the saved one.
    pub fn update_camera(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(old) = self.saved_cameras().into_iter().find(|s| s.id == id) else { return Ok(()) };
        let view = self.view_now(old.id, old.name);
        self.edit_cameras("render.cameras.update", move |d| put(d, &view), cx)
    }

    pub fn rename_camera(&mut self, id: &str, name: String, cx: &mut Context<Self>) -> Result<(), String> {
        let id = id.to_string();
        self.edit_cameras("render.cameras.rename", move |d| rename(d, &id, &name), cx)
    }

    pub fn delete_camera(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let id = id.to_string();
        self.edit_cameras("render.cameras.delete", move |d| remove(d, &id), cx)
    }

    /// Goes to the saved view with its lens and picture, which changes neither the document nor the settings' lens.
    pub fn visit_camera(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(view) = self.saved_cameras().into_iter().find(|s| s.id == id) else { return };
        self.win.display.lend(view.projection);
        display::publish(view.projection);
        camera::set_fov(view.fov);
        picture_frame::store(view.picture);
        self.fly_to(view.reached(), cx);
    }

    /// `f` with the lens and the projection of the settings, whatever saved view is on screen.
    pub(super) fn with_own_lens<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (fov, projection) = (camera::fov_y().to_degrees(), self.win.display.projection);
        camera::apply_stored_fov();
        display::publish(self.win.display.own_projection());
        let out = f(self);
        camera::set_fov(fov);
        display::publish(projection);
        out
    }
}
