//! FundaCAD 1's redefined view cube sides (viewOverride.ts, store setViewOverride): a side looks at a picked model
//! face instead of its axis, kept in the document under `viewOverrides` as `{normal, up}` per side.

use std::f32::consts::FRAC_PI_2;

use fundacad_client::Doc;
use glam::{Vec2, Vec3};
use gpui::{Context, Pixels, Point};
use serde_json::{json, Map, Value};

use super::camera::{Camera, PITCH_LIMIT};
use super::{View, Viewport};
use crate::i18n::{t, t_with};

#[cfg(test)]
#[path = "view_override_tests.rs"]
mod tests;

pub const SIDES: [&str; 6] = ["front", "back", "right", "left", "top", "bottom"];
const KEY: &str = "viewOverrides";
/// Past this |normal.z| the turntable looks straight down or up and the stored up sets the yaw.
const POLE: f32 = 0.999;

fn vec3(v: &Value) -> Option<Vec3> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    let c = |i: usize| a[i].as_f64().filter(|x| x.is_finite()).map(|x| x as f32);
    Some(Vec3::new(c(0)?, c(1)?, c(2)?))
}

/// The side's override as (normal, up), FC1 readViewOverrides: only the six sides and finite 3-vectors count.
pub fn get(doc: &Map<String, Value>, side: &str) -> Option<(Vec3, Vec3)> {
    if !SIDES.contains(&side) {
        return None;
    }
    let o = doc.get(KEY)?.get(side)?;
    Some((vec3(o.get("normal")?)?, vec3(o.get("up")?)?))
}

/// Sets or clears the side's override, dropping `viewOverrides` once it holds none.
pub fn set(doc: &mut Map<String, Value>, side: &str, value: Option<(Vec3, Vec3)>) {
    let a = |v: Vec3| json!([v.x, v.y, v.z]);
    match value {
        Some((n, up)) => {
            let map = doc.entry(KEY).or_insert_with(|| json!({}));
            if !map.is_object() {
                *map = json!({});
            }
            if let Some(m) = map.as_object_mut() {
                m.insert(side.to_string(), json!({"normal": a(n), "up": a(up)}));
            }
        }
        None => {
            let empty = match doc.get_mut(KEY).and_then(Value::as_object_mut) {
                Some(m) => {
                    m.remove(side);
                    m.is_empty()
                }
                None => true,
            };
            if empty {
                doc.remove(KEY);
            }
        }
    }
}

/// The turntable's yaw and pitch that look at the target from `normal`, FC1 setViewDir. The camera has no roll, so
/// `up` only counts straight down or up, where it picks the yaw.
pub fn angles(normal: Vec3, up: Vec3) -> Option<(f32, f32)> {
    let n = normal.try_normalize()?;
    if n.z.abs() <= POLE {
        return Some((n.y.atan2(n.x), n.z.asin()));
    }
    let flat = Vec2::new(up.x, up.y);
    // Straight down the turntable's up is (-cos yaw, -sin yaw), straight up (cos yaw, sin yaw).
    let toward = if n.z > 0. { -flat } else { flat };
    let yaw = if toward.is_finite() && toward.length() > 1e-6 { toward.y.atan2(toward.x) } else { -FRAC_PI_2 };
    Some((yaw, PITCH_LIMIT.copysign(n.z)))
}

/// The override a flat face of `normal` and in-plane X `u` gives, FC1 viewOverrideOf. The up kept is the one this
/// camera shows, so FundaCAD 1 opening the file turns to the same view.
pub fn of_face(normal: Vec3, u: Vec3) -> Option<(Vec3, Vec3)> {
    let n = normal.try_normalize()?;
    let up = n.cross(u).try_normalize().unwrap_or(Vec3::Z);
    let (yaw, pitch) = angles(n, up)?;
    Some((n, Camera { yaw, pitch, ..Camera::default() }.up()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CubePick {
    pub side: &'static str,
    pub missed: bool,
}

impl Viewport {
    pub fn view_override(&self, side: &str) -> Option<(Vec3, Vec3)> {
        get(self.doc()?, side)
    }

    /// Arms the face pick that redefines `side`, the next left press on the model answers it.
    pub fn begin_cube_pick(&mut self, side: &'static str, cx: &mut Context<Self>) {
        self.cube_pick = Some(CubePick { side, missed: false });
        cx.notify();
    }

    pub fn cancel_cube_pick(&mut self, cx: &mut Context<Self>) -> bool {
        let armed = self.cube_pick.take().is_some();
        if armed {
            cx.notify();
        }
        armed
    }

    pub fn reset_view_override(&mut self, side: &'static str, cx: &mut Context<Self>) {
        self.write_override(side, None, cx);
    }

    fn write_override(&mut self, side: &'static str, value: Option<(Vec3, Vec3)>, cx: &mut Context<Self>) {
        let label = Some(t("step.label.view"));
        let edited = self.edit_step(
            None,
            label,
            move |d: &mut Doc| {
                set(d, side, value);
                Ok(())
            },
            cx,
        );
        if let Err(why) = edited {
            self.say(why, cx);
        }
    }

    /// Answers an armed cube pick with the flat face under `position`; a miss keeps it armed, as FC1 does.
    pub(super) fn cube_pick_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(pick) = self.cube_pick else { return false };
        let face = self.face_plane_at(position).and_then(|(p, _)| of_face(p.n.as_vec3(), p.u.as_vec3()));
        let Some(value) = face else {
            self.cube_pick = Some(CubePick { missed: true, ..pick });
            cx.notify();
            return true;
        };
        self.cube_pick = None;
        self.write_override(pick.side, Some(value), cx);
        if let Some(view) = View::of_side(pick.side) {
            self.look_from(view, cx);
        }
        true
    }

    pub(super) fn cube_pick_status(&self) -> Option<String> {
        let pick = self.cube_pick?;
        if pick.missed {
            return Some(t("viewport.cube.noFace"));
        }
        let side = t_with("viewport.cube.face", &[("side", pick.side.into())]);
        Some(t_with("viewport.cube.pickFace", &[("side", side.into())]))
    }
}
