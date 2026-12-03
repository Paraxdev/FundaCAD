//! The Revolve tool's handles on the model, FundaCAD 1's revolvePitchTool.ts: an arrow at the sweep's end along the
//! axis that drags the climb per turn.

#[cfg(test)]
#[path = "gizmo_revolve_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec2, Vec3};
use gpui::{Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::drag::axis_travel;
use super::screw::{self, clamp_drag_pitch, pitch_from_rise, rise_of, screw_path};
use super::Viewport;
use crate::edgedrag as ed;
use crate::sketch::{regions, Editor};
use crate::tools::{self, Doc};

#[derive(Default)]
pub(super) struct Handles {
    /// The run the state below belongs to.
    feature: String,
    grab: Option<Grab>,
    hot: bool,
}

struct Grab {
    rise: f64,
    proj: f64,
    /// The line the pointer is measured along, held still while the arrow is held.
    end: Vec3,
    dir: Vec3,
    angle: f64,
    min_pitch: f64,
    last: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Frame {
    pub origin: DVec3,
    pub dir: DVec3,
    pub angle: f64,
    pub pitch: f64,
    pub end: DVec3,
    /// The arrow's way, along the axis the way the turn climbs, so it flips with a negative rise.
    pub arrow: DVec3,
}

/// The handles for a revolve whose profile holds `profile`. None while the angle or pitch is bound to a parameter,
/// the angle is 0, or the profile point sits on the axis.
pub(super) fn frame_of(f: &Value, profile: DVec3) -> Option<Frame> {
    let angle = f.get("angle")?.as_f64().filter(|a| a.is_finite() && *a != 0.0)?;
    let pitch = match f.get("pitch") {
        None | Some(Value::Null) => 0.0,
        Some(p) => p.as_f64().filter(|p| p.is_finite())?,
    };
    let (origin, dir) = screw::revolve_axis(f)?;
    let end = *screw_path(profile, (origin, dir), angle, pitch, 2).last()?;
    let arrow = if rise_of(angle, pitch) < 0.0 { -dir } else { dir };
    Some(Frame { origin, dir, angle, pitch, end, arrow })
}

/// Pitch 0 removes the key, so a revolve dragged back flat reads as one never given a pitch.
pub(super) fn with_pitch(f: &Value, pitch: f64) -> Value {
    let mut f = f.clone();
    let Some(o) = f.as_object_mut() else { return f };
    let pitch = (pitch * 1e6).round() / 1e6;
    if pitch == 0.0 {
        o.remove("pitch");
    } else {
        o.insert("pitch".into(), json!(pitch));
    }
    f
}

fn point(v: &Value) -> Option<DVec3> {
    let a = v.as_array()?;
    Some(DVec3::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?))
}

fn held_regions(f: &Value) -> Vec<DVec3> {
    f.get("regions").and_then(Value::as_array).map(|a| a.iter().filter_map(point).collect()).unwrap_or_default()
}

/// A point of the swept profile: the first held region, else the first area of the whole sketch.
pub(super) fn profile_point(doc: &Doc, f: &Value) -> Option<DVec3> {
    if f.get("regions").is_some() {
        return held_regions(f).first().copied();
    }
    let e = Editor::open(doc, f.get("sketch")?.as_str()?)?;
    e.fill_points().first().map(|p| DVec3::from_array(*p))
}

/// The profile's reach along the axis: the held regions' outlines, every area for a whole sketch revolve, as the
/// engine sweeps the compound. 0 when it cannot be measured, which clamps nothing.
pub(super) fn min_pitch(doc: &Doc, f: &Value, dir: DVec3) -> f64 {
    let Some(e) = f.get("sketch").and_then(Value::as_str).and_then(|s| Editor::open(doc, s)) else { return 0.0 };
    let held: Option<Vec<DVec2>> =
        f.get("regions").map(|_| held_regions(f).iter().map(|p| e.plane.to_2d(*p)).collect());
    let loops: Vec<Vec<DVec3>> = e
        .regions()
        .into_iter()
        .filter(|o| held.as_ref().is_none_or(|h| h.iter().any(|p| regions::contains(o, *p))))
        .map(|o| o.iter().map(|p| e.plane.to_3d(*p)).collect())
        .collect();
    screw::axial_extent(&loops, dir)
}

fn set_pitch(d: &mut Doc, id: &str, pitch: f64) -> Result<(), String> {
    let at = tools::index_of(d, id).ok_or("the tool's feature is gone")?;
    let list = d.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
    list[at] = with_pitch(&list[at], pitch);
    Ok(())
}

impl Viewport {
    fn ours_revolve(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.feature == self.revolve.feature)
    }

    /// The running revolve's handles. Shown while its regions pick is armed with regions held, a press ends that
    /// pick first, as a profile click does for Extrude.
    pub(super) fn revolve_frame(&self) -> Option<Frame> {
        let tool = self.tool.as_ref()?;
        if self.sketch.is_some() || tool.arm.is_some_and(|a| a.field != "regions") {
            return None;
        }
        let doc = self.doc()?;
        let f = tools::feature(doc, &tool.feature)?;
        if f.get("type").and_then(Value::as_str) != Some("revolve") {
            return None;
        }
        frame_of(f, profile_point(doc, f)?)
    }

    fn on_revolve_arrow(&self, f: &Frame, position: Point<Pixels>) -> bool {
        let reach = self.handle_reach(f.end.as_vec3(), f.arrow.as_vec3(), self.local(position));
        reach.is_some_and(|r| r <= 0.0)
    }

    fn revolve_travel(&self, end: Vec3, dir: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (origin, ray) = self.ray_at(position);
        axis_travel(end, dir, origin, ray).map(f64::from)
    }

    pub(super) fn revolve_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.revolve_frame().filter(|f| self.on_revolve_arrow(f, position)) else { return false };
        let (end, dir) = (f.end.as_vec3(), f.dir.as_vec3());
        let Some(proj) = self.revolve_travel(end, dir, position) else { return false };
        let Some(tool) = self.tool.as_ref() else { return false };
        let id = tool.feature.clone();
        let armed = tool.arm.is_some();
        let min_pitch = self.doc().and_then(|d| Some(min_pitch(d, tools::feature(d, &id)?, f.dir))).unwrap_or(0.0);
        if armed {
            self.set_arm(None, cx);
        }
        self.revolve = Handles {
            feature: id,
            grab: Some(Grab {
                rise: rise_of(f.angle, f.pitch),
                proj,
                end,
                dir,
                angle: f.angle,
                min_pitch,
                last: f.pitch,
            }),
            hot: true,
        };
        self.hover = None;
        cx.notify();
        true
    }

    /// Drags a held arrow, else lights it under the cursor. True when it took the move.
    pub(super) fn revolve_move(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.revolve.grab.as_ref().filter(|_| self.ours_revolve()) else {
            let hot = self.revolve_frame().is_some_and(|f| self.on_revolve_arrow(&f, position));
            if hot != self.revolve.hot {
                self.revolve.hot = hot;
                cx.notify();
            }
            return false;
        };
        let Some(proj) = self.revolve_travel(g.end, g.dir, position) else { return true };
        let Some(pitch) = pitch_from_rise(g.rise + proj - g.proj, g.angle) else { return true };
        let pitch = ed::snap(pitch, ed::snap_step(self.mm_per_px(g.end), fine));
        let pitch = clamp_drag_pitch(pitch, g.min_pitch, g.angle);
        if pitch == g.last {
            return true;
        }
        if let Some(g) = self.revolve.grab.as_mut() {
            g.last = pitch;
        }
        if let Some(Err(why)) = self.run_edit(|r, d| set_pitch(d, &r.feature, pitch), cx) {
            self.say(why, cx);
        }
        true
    }

    pub(super) fn revolve_release(&mut self, cx: &mut Context<Self>) -> bool {
        if self.revolve.grab.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    pub(super) fn revolve_held(&self) -> bool {
        self.revolve.grab.is_some() && self.ours_revolve()
    }

    pub(super) fn revolve_cursor(&self) -> Option<CursorStyle> {
        match (self.revolve_held(), self.revolve.hot && self.revolve_frame().is_some()) {
            (true, _) => Some(CursorStyle::ClosedHand),
            (false, true) => Some(CursorStyle::OpenHand),
            _ => None,
        }
    }

    /// The pitch arrow, lit while hovered or held and in `cut` while the build refuses the revolve.
    pub(super) fn paint_revolve(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some(f) = self.revolve_frame() else { return };
        let end = f.end.as_vec3();
        let Some((a, k)) = self.handle_px(end, f.arrow.as_vec3()) else { return };
        let id = self.tool.as_ref().map(|t| t.feature.as_str()).unwrap_or_default();
        let refused = self.issues.iter().any(|i| i.feature_id == id && !i.warning);
        let color = match (refused, self.revolve_held() || self.revolve.hot) {
            (true, _) => cut,
            (false, true) => hot,
            (false, false) => idle,
        };
        let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        super::gizmo::drag_handle(window, a + o, k + o, self.handle_scale(end), color, bg);
    }
}
